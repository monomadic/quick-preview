#import <AppKit/AppKit.h>
#import <dispatch/dispatch.h>

typedef struct {
    double x;
    double y;
    double width;
    double height;
    unsigned long long presentation_options;
} QPWindowFrame;

// This is a normal borderless window resize, not macOS Spaces fullscreen.
// setFrame:display:animate:NO avoids the system maximize animation.
bool quick_preview_set_expanded(bool expand, QPWindowFrame *saved) {
    NSWindow *window = NSApp.keyWindow;
    if (!window || !saved) return false;

    NSRect target;
    if (expand) {
        NSScreen *screen = window.screen;
        if (!screen) return false;
        NSRect frame = window.frame;
        *saved = (QPWindowFrame){frame.origin.x, frame.origin.y,
                                 frame.size.width, frame.size.height,
                                 NSApp.presentationOptions};
        target = screen.frame;
    } else {
        target = NSMakeRect(saved->x, saved->y,
                            saved->width, saved->height);
    }
    // A frame change inside eframe's paint callback enters AppKit's resize
    // handling reentrantly. Apply it on the next main-loop turn instead.
    NSApplicationPresentationOptions presentation = expand
        ? (NSApplicationPresentationAutoHideDock | NSApplicationPresentationAutoHideMenuBar)
        : (NSApplicationPresentationOptions)saved->presentation_options;
    dispatch_async(dispatch_get_main_queue(), ^{
        [NSApp setPresentationOptions:presentation];
        [window setFrame:target display:NO animate:NO];
    });
    return true;
}
