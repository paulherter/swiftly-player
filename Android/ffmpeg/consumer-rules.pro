# libffmpegJNI.so looks these up by name when it loads (JNI_OnLoad) and calls back into them while decoding. Without the method the library
# refuses to load in a shrunk build: no AC-3, E-AC-3, DTS or TrueHD once the device's own decoder fails or is missing.
# `Werkzeuge/ffmpeg-keep-check.py` proves it on the finished package.
-keepclasseswithmembernames,includedescriptorclasses class androidx.media3.decoder.ffmpeg.** { native <methods>; }
-keep,includedescriptorclasses class androidx.media3.decoder.ffmpeg.FfmpegAudioDecoder {
    private java.nio.ByteBuffer growOutputBuffer(androidx.media3.decoder.SimpleDecoderOutputBuffer, int);
}
