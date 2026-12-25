// Only compiled into disposable diagnostics builds. Reads the window from inside
// the application the way an assistive tool does. The first reading makes the
// application describe its controls from the next frame on.
#import <AppKit/AppKit.h>
#include <string.h>

static id NRRTextArea(NSArray *elements) {
    for (id element in elements) {
        if ([[element accessibilityRole] isEqual:NSAccessibilityTextAreaRole]) return element;
        id found = NRRTextArea([element accessibilityChildren]);
        if (found) return found;
    }
    return nil;
}

// The text of the first text area, which the caller has to free, and its
// selection in UTF-16 units. Returns nothing until there is a text area.
char *nrr_described_text(void *view, size_t selection[2]) {
    NSView *content = ((__bridge NSView *)view).window.contentView;
    id area = NRRTextArea(content.accessibilityChildren);
    if (!area) return NULL;
    NSRange range = [area accessibilitySelectedTextRange];
    selection[0] = range.location;
    selection[1] = NSMaxRange(range);
    NSRange all = NSMakeRange(0, [area accessibilityNumberOfCharacters]);
    NSString *text = [area accessibilityStringForRange:all];
    return text ? strdup(text.UTF8String) : NULL;
}
