// mic-helper — perekam mikrofon native untuk NaraSuara (AVFoundation).
// Berjalan sebagai child process di dalam bundle NaraSuara.app sehingga
// prompt izin mikrofon macOS teratribusi ke NaraSuara (bukan ffmpeg).
//
// Pemakaian:
//   mic-helper status            -> {"status":"authorized|denied|notDetermined|restricted"}
//   mic-helper devices           -> {"devices":[{"name":...,"uid":...,"default":bool}]}
//   mic-helper record <out.wav>  -> minta izin bila perlu, rekam 48kHz mono WAV.
//                                   Cetak {"event":"started"} saat mulai,
//                                   berhenti saat menerima baris "stop" di stdin
//                                   (atau EOF / maks 180 detik), lalu cetak
//                                   {"event":"done","duration_s":..,"peak_db":..}
//                                   Exit 3 + {"event":"error","error":"denied"} bila izin ditolak.
import AVFoundation
import Foundation

func emit(_ obj: [String: Any]) {
    if let data = try? JSONSerialization.data(withJSONObject: obj),
       let line = String(data: data, encoding: .utf8) {
        print(line)
        fflush(stdout)
    }
}

func statusName(_ s: AVAuthorizationStatus) -> String {
    switch s {
    case .authorized: return "authorized"
    case .denied: return "denied"
    case .restricted: return "restricted"
    case .notDetermined: return "notDetermined"
    @unknown default: return "notDetermined"
    }
}

let args = CommandLine.arguments
let cmd = args.count > 1 ? args[1] : "status"

switch cmd {
case "status":
    emit(["status": statusName(AVCaptureDevice.authorizationStatus(for: .audio))])

case "devices":
    let session = AVCaptureDevice.DiscoverySession(
        deviceTypes: [.microphone, .external], mediaType: .audio, position: .unspecified)
    let def = AVCaptureDevice.default(for: .audio)
    emit(["devices": session.devices.map {
        ["name": $0.localizedName, "uid": $0.uniqueID, "default": $0.uniqueID == def?.uniqueID] as [String: Any]
    }])

case "record":
    guard args.count > 2 else { emit(["event": "error", "error": "usage"]); exit(2) }
    let outURL = URL(fileURLWithPath: args[2])

    // Minta izin bila belum pernah ditanya — inilah yang memicu prompt macOS.
    if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
        let sem = DispatchSemaphore(value: 0)
        AVCaptureDevice.requestAccess(for: .audio) { _ in sem.signal() }
        _ = sem.wait(timeout: .now() + 120)
    }
    let status = AVCaptureDevice.authorizationStatus(for: .audio)
    guard status == .authorized else {
        emit(["event": "error", "error": "denied", "status": statusName(status)])
        exit(3)
    }

    let settings: [String: Any] = [
        AVFormatIDKey: Int(kAudioFormatLinearPCM),
        AVSampleRateKey: 48000.0,
        AVNumberOfChannelsKey: 1,
        AVLinearPCMBitDepthKey: 16,
        AVLinearPCMIsFloatKey: false,
        AVLinearPCMIsBigEndianKey: false,
        AVLinearPCMIsNonInterleaved: false,
    ]
    let recorder: AVAudioRecorder
    do {
        recorder = try AVAudioRecorder(url: outURL, settings: settings)
    } catch {
        emit(["event": "error", "error": "recorder: \(error.localizedDescription)"])
        exit(4)
    }
    recorder.isMeteringEnabled = true
    recorder.prepareToRecord()
    guard recorder.record() else {
        emit(["event": "error", "error": "record() gagal"])
        exit(4)
    }
    let startedAt = Date()
    emit(["event": "started"])

    var peakDb: Float = -160
    let peakLock = NSLock()
    let meter = DispatchSource.makeTimerSource(queue: DispatchQueue.global(qos: .utility))
    meter.schedule(deadline: .now(), repeating: .milliseconds(100))
    meter.setEventHandler {
        recorder.updateMeters()
        let p = recorder.peakPower(forChannel: 0)
        peakLock.lock(); if p > peakDb { peakDb = p }; peakLock.unlock()
    }
    meter.resume()

    // Tunggu perintah stop dari stdin (maks 180 detik).
    let deadline = Date().addingTimeInterval(180)
    while Date() < deadline {
        guard let line = readLine() else { break }  // EOF = stop
        if line.trimmingCharacters(in: .whitespaces) == "stop" { break }
    }
    meter.cancel()
    recorder.stop()
    peakLock.lock(); let peak = peakDb; peakLock.unlock()
    emit([
        "event": "done",
        "duration_s": (Date().timeIntervalSince(startedAt) * 100).rounded() / 100,
        "peak_db": (Double(peak) * 10).rounded() / 10,
    ])

default:
    emit(["event": "error", "error": "unknown command"])
    exit(2)
}
