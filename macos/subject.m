// Small synchronous bridge for the Vision foreground request. Rust owns the
// input and output buffers. Vision retains only a private copy of the source.
#import <Foundation/Foundation.h>
#import <Vision/Vision.h>
#import <CoreVideo/CoreVideo.h>
#import <CoreGraphics/CoreGraphics.h>

static BOOL copyMask(CVPixelBufferRef mask, size_t w, size_t h, uint8_t *out) {
    OSType fmt = CVPixelBufferGetPixelFormatType(mask);
    BOOL isFloat = fmt == kCVPixelFormatType_OneComponent32Float;
    if ((!isFloat && fmt != kCVPixelFormatType_OneComponent8) ||
        CVPixelBufferGetWidth(mask) != w || CVPixelBufferGetHeight(mask) != h ||
        CVPixelBufferGetBytesPerRow(mask) < w * (isFloat ? 4 : 1)) return NO;
    if (CVPixelBufferLockBaseAddress(mask, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess)
        return NO;
    const uint8_t *base = CVPixelBufferGetBaseAddress(mask);
    if (base) {
        for (size_t y=0; y<h; y++) {
            const uint8_t *row = base + y*CVPixelBufferGetBytesPerRow(mask);
            if (isFloat) {
                const float *values = (const float *)row;
                for (size_t x=0; x<w; x++) {
                    out[y*w+x] = (uint8_t)(255.f*fminf(1.f,fmaxf(0.f,values[x]))+0.5f);
                }
            } else {
                memcpy(out+y*w,row,w);
            }
        }
    }
    CVPixelBufferUnlockBaseAddress(mask,kCVPixelBufferLock_ReadOnly);
    return base != NULL;
}

static VNImageRequestHandler *imageHandler(const uint8_t *rgba, size_t w, size_t h) {
    NSData *bytes = [NSData dataWithBytes:rgba length:4*w*h];
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)bytes);
    if (!provider) return nil;
    CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(w,h,8,32,4*w,color,
        kCGBitmapByteOrder32Big | kCGImageAlphaLast,provider,NULL,false,kCGRenderingIntentDefault);
    CGDataProviderRelease(provider);
    CGColorSpaceRelease(color);
    if (!image) return nil;
    VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:image options:@{}];
    CGImageRelease(image);
    return handler;
}

// Interactive callers can opt into separate instance mattes. The scratch
// pointer is borrowed from Rust for this synchronous request only.
typedef int (*AddMatte)(void *, const uint8_t *, size_t, size_t);
int pico_subject(const uint8_t *rgba, size_t w, size_t h, uint8_t *out,
                 uint8_t *scratch, void *context, AddMatte add) {
    @autoreleasepool {
        @try {
            if (@available(macOS 14.0, *)) {
                VNImageRequestHandler *handler = imageHandler(rgba,w,h);
                if (!handler) return 2;
                VNGenerateForegroundInstanceMaskRequest *request = [VNGenerateForegroundInstanceMaskRequest new];
                if (![handler performRequests:@[request] error:NULL]) return 3;
                VNInstanceMaskObservation *instances = request.results.firstObject;
                if (instances.allInstances.count == 0) return 4;
                CVPixelBufferRef mask = [instances generateScaledMaskForImageForInstances:instances.allInstances
                    fromRequestHandler:handler error:NULL];
                if (!mask) return 5;
                BOOL ok = copyMask(mask,w,h,out);
                CVPixelBufferRelease(mask);
                if (!ok) return 6;
                NSUInteger n = instances.allInstances.count;
                if (scratch && add && n > 1 && n <= 12 && n*w*h <= 96*1024*1024) {
                    NSIndexSet *all = instances.allInstances;
                    for (NSUInteger index = all.firstIndex; index != NSNotFound; index = [all indexGreaterThanIndex:index]) {
                        @autoreleasepool {
                            NSIndexSet *one = [NSIndexSet indexSetWithIndex:index];
                            CVPixelBufferRef layer = [instances generateScaledMaskForImageForInstances:one
                                fromRequestHandler:handler error:NULL];
                            if (!layer) return 8;
                            BOOL copied = copyMask(layer,w,h,scratch);
                            CVPixelBufferRelease(layer);
                            if (!copied || !add(context,scratch,w,h)) return 8;
                        }
                    }
                }
                return 0;
            }
            return 1;
        } @catch (NSException *exception) {
            return 7;
        }
    }
}


int pico_document(const uint8_t *rgba, size_t w, size_t h, double *out) {
    @autoreleasepool {
        @try {
            VNImageRequestHandler *handler = imageHandler(rgba,w,h);
            if (!handler) return 2;
            VNDetectDocumentSegmentationRequest *doc = [VNDetectDocumentSegmentationRequest new];
            VNRectangleObservation *page = nil;
            if ([handler performRequests:@[doc] error:NULL]) page = doc.results.firstObject;
            if (!page || page.confidence < 0.35f) {
                VNDetectRectanglesRequest *rect = [VNDetectRectanglesRequest new];
                rect.minimumAspectRatio = 0.18f;
                rect.minimumSize = 0.22f;
                rect.quadratureTolerance = 40.0f;
                if (![handler performRequests:@[rect] error:NULL]) return 3;
                page = rect.results.firstObject;
            }
            if (!page) return 4;
            CGPoint corners[] = {page.topLeft,page.topRight,page.bottomRight,page.bottomLeft};
            for (int i=0; i<4; ++i) {
                out[2*i] = corners[i].x;
                out[2*i+1] = 1.0-corners[i].y;
            }
            return 0;
        } @catch (NSException *exception) {
            return 7;
        }
    }
}

typedef void (*PicoLine)(void *, const char *, size_t, double, double, double, double);

int pico_read_text(const uint8_t *rgba, size_t w, size_t h, int language,
                   int correction, void *result, PicoLine append) {
    @autoreleasepool {
        @try {
            VNImageRequestHandler *handler = imageHandler(rgba,w,h);
            if (!handler) return 2;
            VNRecognizeTextRequest *request = [VNRecognizeTextRequest new];
            request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
            request.usesLanguageCorrection = correction != 0;
            if (language == 1) {
                request.recognitionLanguages = @[@"zh-Hans", @"en-US"];
            } else if (language == 2) {
                request.recognitionLanguages = @[@"en-US"];
            } else {
                request.automaticallyDetectsLanguage = YES;
            }
            if (![handler performRequests:@[request] error:NULL]) return 3;
            for (VNRecognizedTextObservation *row in request.results) {
                VNRecognizedText *top = [row topCandidates:1].firstObject;
                NSData *text = [top.string dataUsingEncoding:NSUTF8StringEncoding];
                if (!text.length) continue;
                CGRect box = row.boundingBox;
                append(result, text.bytes, text.length, CGRectGetMinX(box), 1-CGRectGetMaxY(box),
                       CGRectGetMaxX(box), 1-CGRectGetMinY(box));
            }
            return 0;
        } @catch (NSException *exception) {
            return 7;
        }
    }
}

// Separate, explicit read command. Nothing here opens a URL or changes
// the clipboard. Detection for redaction below still returns boxes only.
int pico_read_codes(const uint8_t *rgba, size_t w, size_t h, void *result, PicoLine append) {
    @autoreleasepool {
        @try {
            VNImageRequestHandler *handler = imageHandler(rgba,w,h);
            if (!handler) return 2;
            VNDetectBarcodesRequest *request = [VNDetectBarcodesRequest new];
            if (![handler performRequests:@[request] error:NULL]) return 3;
            if (request.results.count > 256) return 4;
            for (VNBarcodeObservation *item in request.results) {
                NSData *text = [item.payloadStringValue dataUsingEncoding:NSUTF8StringEncoding];
                if (!text.length || text.length > 16384) continue;
                CGRect box = item.boundingBox;
                append(result, text.bytes, text.length, CGRectGetMinX(box), 1-CGRectGetMaxY(box),
                       CGRectGetMaxX(box), 1-CGRectGetMinY(box));
            }
            return 0;
        } @catch (NSException *exception) {
            return 7;
        }
    }
}

// Only expose rectangles in the privacy tool, never barcode payloads or face data.
int pico_locate(const uint8_t *rgba, size_t w, size_t h, int faces,
                double *boxes, size_t capacity) {
    @autoreleasepool {
        @try {
            VNImageRequestHandler *handler = imageHandler(rgba,w,h);
            if (!handler) return -1;
            VNRequest *request;
            if (faces) request = [VNDetectFaceRectanglesRequest new];
            else request = [VNDetectBarcodesRequest new];
            if (![handler performRequests:@[request] error:NULL]) return -2;
            size_t count=0;
            for (VNObservation *observation in request.results) {
                if (![observation isKindOfClass:[VNDetectedObjectObservation class]]) continue;
                if (count>=capacity) return -3;
                CGRect box = ((VNDetectedObjectObservation *)observation).boundingBox;
                double *p = boxes+4*count++;
                p[0]=CGRectGetMinX(box); p[1]=1.0-CGRectGetMaxY(box);
                p[2]=CGRectGetMaxX(box); p[3]=1.0-CGRectGetMinY(box);
            }
            return (int)count;
        } @catch (NSException *exception) {
            return -4;
        }
    }
}
