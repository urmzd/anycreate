// people <in> all|largest    Writes one grey picture for each frame to standard output. White is a person.
// The first line on standard error is JSON with the size and the speed.
import AVFoundation
import CoreImage
import Vision

func stop(_ why: String) -> Never { FileHandle.standardError.write("\(why)\n".data(using: .utf8)!); exit(1) }
let a = CommandLine.arguments
guard a.count == 3 else { stop("people <in> all|largest") }
let asset = AVURLAsset(url: URL(fileURLWithPath: a[1]))
guard let track = try? await asset.loadTracks(withMediaType: .video).first else { stop("There is no picture in \(a[1])") }
let fps = try await track.load(.nominalFrameRate), turn = try await track.load(.preferredTransform)
let box = CGRect(origin: .zero, size: try await track.load(.naturalSize)).applying(turn)
let w = Int(abs(box.width)), h = Int(abs(box.height))
FileHandle.standardError.write("{\"width\": \(w), \"height\": \(h), \"fps\": \(fps)}\n".data(using: .utf8)!)

let reader = try AVAssetReader(asset: asset)
let output = AVAssetReaderTrackOutput(track: track, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA]); reader.add(output); reader.startReading()
let context = CIContext(options: [.workingColorSpace: NSNull()])
let turned = turn.isIdentity ? nil : turn
while let s = output.copyNextSampleBuffer() {
  autoreleasepool {
    guard let b = CMSampleBufferGetImageBuffer(s) else { return }
    var picture = CIImage(cvPixelBuffer: b)
    if let turned { // video turns from the top left, Core Image from the bottom left
      let flip = CGAffineTransform(scaleX: 1, y: -1)
      picture = picture.transformed(by: flip.concatenating(turned).concatenating(flip))
      picture = picture.transformed(by: CGAffineTransform(translationX: -picture.extent.minX, y: -picture.extent.minY))
    }
    var bytes = [UInt8](repeating: 0, count: w * h)
    let handler = VNImageRequestHandler(ciImage: picture), request = VNGeneratePersonInstanceMaskRequest()
    try? handler.perform([request])
    if let found = request.results?.first, !found.allInstances.isEmpty {
      var who = found.allInstances
      if a[2] == "largest" { who = IndexSet(integer: largest(found)) }
      if let mask = try? found.generateScaledMaskForImage(forInstances: who, from: handler) {
        context.render(CIImage(cvPixelBuffer: mask), toBitmap: &bytes, rowBytes: w, bounds: CGRect(x: 0, y: 0, width: w, height: h), format: .L8, colorSpace: nil)
      }
    }
    FileHandle.standardOutput.write(Data(bytes))
  }
}
if reader.status == .failed { stop("The clip stopped: \(reader.error?.localizedDescription ?? "no reason")") }

func largest(_ o: VNInstanceMaskObservation) -> Int {
  let m = o.instanceMask; CVPixelBufferLockBaseAddress(m, .readOnly); defer { CVPixelBufferUnlockBaseAddress(m, .readOnly) }
  var count = [Int](repeating: 0, count: 256)
  let base = CVPixelBufferGetBaseAddress(m)!.assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRow(m)
  for y in 0..<CVPixelBufferGetHeight(m) { for x in 0..<CVPixelBufferGetWidth(m) { count[Int(base[y * row + x])] += 1 } }
  return o.allInstances.max { count[$0] < count[$1] } ?? 1
}
