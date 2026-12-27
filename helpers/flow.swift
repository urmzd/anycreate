// flow slow <in> <out> <factor>            new frames between the real ones. Every real frame stays.
// flow blur <in> <out> <strength 1..100>   motion blur that follows the movement.
// Uses the optical flow of macOS 15.4 or later. Writes ProRes, so a second pass loses nothing.
import AVFoundation
import VideoToolbox

func stop(_ why: String) -> Never { FileHandle.standardError.write("\(why)\n".data(using: .utf8)!); exit(1) }
let a = CommandLine.arguments
guard a.count == 5, let n = Int(a[4]), n >= 1 else { stop("flow slow|blur <in> <out> <number>") }
let mode = a[1]
let asset = AVURLAsset(url: URL(fileURLWithPath: a[2]))
guard let track = try? await asset.loadTracks(withMediaType: .video).first else { stop("There is no picture in \(a[2])") }
let size = try await track.load(.naturalSize), fps = try await track.load(.nominalFrameRate), turn = try await track.load(.preferredTransform)
let w = Int(size.width), h = Int(size.height)

let processor = VTFrameProcessor()
var src: [String: any Sendable], dst: [String: any Sendable]
if mode == "slow" {
  guard VTFrameRateConversionConfiguration.isSupported, let c = VTFrameRateConversionConfiguration(frameWidth: w, frameHeight: h, usePrecomputedFlow: false, qualityPrioritization: .quality, revision: .revision1) else { stop("This Mac cannot make slow motion at \(w) by \(h)") }
  src = c.sourcePixelBufferAttributes; dst = c.destinationPixelBufferAttributes; try processor.startSession(configuration: c)
} else {
  guard VTMotionBlurConfiguration.isSupported, let c = VTMotionBlurConfiguration(frameWidth: w, frameHeight: h, usePrecomputedFlow: false, qualityPrioritization: .quality, revision: .revision1) else { stop("This Mac cannot make motion blur at \(w) by \(h)") }
  src = c.sourcePixelBufferAttributes; dst = c.destinationPixelBufferAttributes; try processor.startSession(configuration: c)
}

let reader = try AVAssetReader(asset: asset)
let output = AVAssetReaderTrackOutput(track: track, outputSettings: src); reader.add(output); reader.startReading()
try? FileManager.default.removeItem(atPath: a[3])
let writer = try AVAssetWriter(outputURL: URL(fileURLWithPath: a[3]), fileType: .mov)
let input = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.proRes422HQ, AVVideoWidthKey: w, AVVideoHeightKey: h])
input.transform = turn
let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: dst)
writer.add(input); writer.startWriting(); writer.startSession(atSourceTime: .zero)

// Slow motion keeps the frame rate of the clip, so a factor of 4 plays four times slower.
let rate = Int32((fps * 1000).rounded())
let step = mode == "slow" ? n : 1
var written: Int64 = 0, made = 0
func put(_ b: CVPixelBuffer) { while !input.isReadyForMoreMediaData { usleep(500) }; adaptor.append(b, withPresentationTime: CMTime(value: written * 1000, timescale: rate)); written += 1 }
func blank() -> CVPixelBuffer { var b: CVPixelBuffer?; CVPixelBufferPoolCreatePixelBuffer(nil, adaptor.pixelBufferPool!, &b); return b! }
func run(_ p: any VTFrameProcessorParameters) {
  let s = DispatchSemaphore(value: 0)
  processor.process(parameters: p) { _, e in if let e { stop("The frame processor stopped: \(e.localizedDescription)") }; s.signal() }
  s.wait()
}
func next(_ i: Int64) -> VTFrameProcessorFrame? {
  guard let s = output.copyNextSampleBuffer(), let b = CMSampleBufferGetImageBuffer(s) else { return nil }
  return VTFrameProcessorFrame(buffer: b, presentationTimeStamp: CMTime(value: i * Int64(step) * 1000, timescale: rate))
}
var i: Int64 = 0, before: VTFrameProcessorFrame? = nil, now = next(0)
while let f = now {
  i += 1; let after = next(i)
  let order = before == nil
  if mode == "slow" {
    put(f.buffer)
    if let after, step > 1 {
      let outs = (1..<step).map { k in VTFrameProcessorFrame(buffer: blank(), presentationTimeStamp: CMTime(value: ((i - 1) * Int64(step) + Int64(k)) * 1000, timescale: rate))! }
      run(VTFrameRateConversionParameters(sourceFrame: f, nextFrame: after, opticalFlow: nil, interpolationPhase: (1..<step).map { Float($0) / Float(step) }, submissionMode: order ? .random : .sequential, destinationFrames: outs)!)
      outs.forEach { put($0.buffer) }; made += step - 1
    }
  } else {
    let o = VTFrameProcessorFrame(buffer: blank(), presentationTimeStamp: f.presentationTimeStamp)!
    run(VTMotionBlurParameters(sourceFrame: f, nextFrame: after, previousFrame: before, nextOpticalFlow: nil, previousOpticalFlow: nil, motionBlurStrength: n, submissionMode: order ? .random : .sequential, destinationFrame: o)!); put(o.buffer); made += 1
  }
  before = f; now = after
}
processor.endSession(); input.markAsFinished(); await writer.finishWriting()
if writer.status != .completed { stop("The clip is not written: \(writer.error?.localizedDescription ?? "no reason")") }
print("{\"frames\": \(written), \"made\": \(made), \"fps\": \(fps)}")
