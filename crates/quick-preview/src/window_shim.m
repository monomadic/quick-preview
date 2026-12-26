#import <AppKit/AppKit.h>

typedef struct {
    double x;
    double y;
    double width;
    double height;
} QPWindowFrame;

// This is a normal borderless window resize, not macOS Spaces fullscreen.
// setFrame:display:animate:NO avoids the system maximize animation.
bool quick_preview_set_expanded(bool expand, QPWindowFrame *saved) {
    NSWindow *window = NSApp.keyWindow;
    if (!window || !saved) return false;

    if (expand) {
        NSScreen *screen = window.screen;
        if (!screen) return false;
        NSRect frame = window.frame;
        *saved = (QPWindowFrame){frame.origin.x, frame.origin.y,
                                 frame.size.width, frame.size.height};
        // Let the normal WGPU resize event paint the new surface. Forcing a
        // synchronous AppKit display here stalls the playing window.
        [window setFrame:screen.visibleFrame display:NO animate:NO];
    } else {
        NSRect frame = NSMakeRect(saved->x, saved->y,
                                  saved->width, saved->height);
        [window setFrame:frame display:NO animate:NO];
    }
    return true;
}
