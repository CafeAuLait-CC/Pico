#import <AppKit/AppKit.h>
#include <stdbool.h>

bool pico_primary_language(char *buf, size_t size) {
    @autoreleasepool {
        NSString *tag = NSLocale.preferredLanguages.firstObject;
        return [tag getCString:buf maxLength:size encoding:NSUTF8StringEncoding];
    }
}

bool pico_increase_contrast(void) {
    return NSThread.isMainThread && NSWorkspace.sharedWorkspace.accessibilityDisplayShouldIncreaseContrast;
}

// Dock may still have the previous bundle icon cached after a local rebuild.
void pico_load_app_icon(void) {
    NSBundle *bundle = NSBundle.mainBundle;
    NSString *name = [bundle objectForInfoDictionaryKey:@"CFBundleIconFile"];
    if (name.length == 0) return;
    NSURL *url = [bundle URLForResource:name withExtension:nil];
    if (url == nil) return;
    NSImage *image = [[NSImage alloc] initWithContentsOfURL:url];
    if (image.isValid) NSApp.applicationIconImage = image;
}
