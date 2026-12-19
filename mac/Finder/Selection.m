#import "Selection.h"
#import <AppKit/AppKit.h>

// Finder Sync can report the selection without granting its sandbox read access.
// The editor performs normal file I/O with its own macOS permissions. Never put
// a file URL in the launch request or touch the user's general pasteboard.
static NSString *const selectionType = @"me.ymg.notepadrr.finder-selection";
static NSString *const prefix = @"nrr-open://selection/";
static const NSTimeInterval lifetime = 60;

static NSPasteboard *boardFor(NSString *request) {
    if (![request hasPrefix:prefix] || request.length != prefix.length + 36) return nil;
    NSString *identifier = [request substringFromIndex:prefix.length];
    NSUUID *uuid = [[NSUUID alloc] initWithUUIDString:identifier];
    if (!uuid || ![uuid.UUIDString isEqualToString:identifier.uppercaseString]) return nil;
    NSString *name = [selectionType stringByAppendingFormat:@".%@", uuid.UUIDString];
    return [NSPasteboard pasteboardWithName:name];
}

static NSArray<NSString *> *validatedPaths(id payload) {
    if (![payload isKindOfClass:NSDictionary.class]) return nil;
    NSDate *created = payload[@"created"];
    NSArray *paths = payload[@"paths"];
    if (![created isKindOfClass:NSDate.class] || ![paths isKindOfClass:NSArray.class]) return nil;
    NSTimeInterval age = -created.timeIntervalSinceNow;
    if (!(age >= 0 && age <= lifetime) || !paths.count) return nil;
    for (NSString *path in paths) {
        if (![path isKindOfClass:NSString.class] || ![path hasPrefix:@"/"] ||
            [path hasPrefix:@"//"] || !path.UTF8String ||
            [path rangeOfString:@"\0"].location != NSNotFound) return nil;
    }
    return paths;
}

NSURL *NRRPublishSelection(NSArray<NSURL *> *urls) {
    if (!urls.count) return nil;
    NSMutableArray *paths = [NSMutableArray arrayWithCapacity:urls.count];
    for (NSURL *url in urls) {
        if (!url.isFileURL || url.host.length || url.hasDirectoryPath || !url.path.length) return nil;
        [paths addObject:url.path];
    }
    NSDictionary *payload = @{@"paths": paths, @"created": NSDate.date};
    if (!validatedPaths(payload)) return nil;
    NSString *request = [prefix stringByAppendingString:NSUUID.UUID.UUIDString];
    NSPasteboard *board = boardFor(request);
    [board clearContents];
    if (![board setPropertyList:payload forType:selectionType]) {
        [board releaseGlobally];
        return nil;
    }
    // Clean up abandoned requests if the editor never handles the launch.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(lifetime * NSEC_PER_SEC)),
                   dispatch_get_main_queue(), ^{
        [board releaseGlobally];
    });
    return [NSURL URLWithString:request];
}

void NRRDiscardSelection(NSURL *request) {
    [boardFor(request.absoluteString) releaseGlobally];
}

void nrr_take_selection(const char *request, void *context,
                        void (*receive)(void *context, const char *path)) {
    @autoreleasepool {
        NSPasteboard *board = boardFor([NSString stringWithUTF8String:request]);
        if (!board) return;
        id payload = [board propertyListForType:selectionType];
        [board releaseGlobally];
        for (NSString *path in validatedPaths(payload)) {
            receive(context, path.UTF8String);
        }
    }
}
