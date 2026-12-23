// Nuvio on macOS only asks for the graphics card, and the Macs that run the check on GitHub have none.
// This gives it Apple's software renderer there. check.py builds it and loads it into Nuvio.
#include <OpenGL/OpenGL.h>

static int has_value(CGLPixelFormatAttribute name) {
    switch ((int)name) {
        case kCGLPFAColorSize: case kCGLPFAAlphaSize: case kCGLPFADepthSize: case kCGLPFAStencilSize:
        case kCGLPFASampleBuffers: case kCGLPFASamples: case kCGLPFARendererID: case kCGLPFADisplayMask:
        case kCGLPFAOpenGLProfile: case kCGLPFAVirtualScreenCount:
            return 1;
        default:
            return 0;
    }
}

static CGLError choose(const CGLPixelFormatAttribute *wanted, CGLPixelFormatObj *format, GLint *count) {
    CGLError error = CGLChoosePixelFormat(wanted, format, count);
    if (error == kCGLNoError && *format) return error;
    CGLPixelFormatAttribute less[64];
    int n = 0;
    for (int i = 0; wanted[i] && n < 62; i++) {
        if (wanted[i] == kCGLPFAAccelerated || wanted[i] == kCGLPFANoRecovery) continue;
        less[n++] = wanted[i];
        if (has_value(wanted[i])) less[n++] = wanted[++i];
    }
    less[n] = (CGLPixelFormatAttribute)0;
    return CGLChoosePixelFormat(less, format, count);
}

__attribute__((used, section("__DATA,__interpose")))
static const struct { const void *mine, *apples; } swap = { (const void *)choose, (const void *)CGLChoosePixelFormat };
