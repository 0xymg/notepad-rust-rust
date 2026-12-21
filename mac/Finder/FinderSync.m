#import <AppKit/AppKit.h>
#import "Selection.h"
#import <FinderSync/FinderSync.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

@interface NotepadRRFinder : FIFinderSync
@end

@implementation NotepadRRFinder
- (instancetype)init {
    if ((self = [super init])) {
        // Only supply menus. No badges, directory scans or file observers.
        FIFinderSyncController.defaultController.directoryURLs =
            [NSSet setWithObject:[NSURL fileURLWithPath:@"/" isDirectory:YES]];
    }
    return self;
}

// Finder's sandbox may not resolve the host's imported UTIs. Use the same
// built-in suffixes as the editor without opening any of the selected files.
static NSSet<NSString *> *editorExtensions(void) {
    static NSSet<NSString *> *extensions;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSURL *url = [NSBundle.mainBundle URLForResource:@"TextExtensions" withExtension:@"json"];
        NSData *data = url ? [NSData dataWithContentsOfURL:url] : nil;
        NSDictionary *registry = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
        if ([registry isKindOfClass:NSDictionary.class]) extensions = [NSSet setWithArray:registry.allKeys];
    });
    return extensions;
}

static BOOL isText(NSURL *url) {
    if (!url.isFileURL || url.hasDirectoryPath) return NO;
    if ([editorExtensions() containsObject:url.pathExtension.lowercaseString]) return YES;
    if ([@[@"Makefile", @"Dockerfile", @"README", @"LICENSE", @".gitignore", @".env"]
            containsObject:url.lastPathComponent]) return YES;
    if (!url.pathExtension.length) return NO;
    UTType *type = [UTType typeWithFilenameExtension:url.pathExtension];
    return [type conformsToType:UTTypePlainText] || [type conformsToType:UTTypeSourceCode]
        || [type conformsToType:UTTypeJSON] || [type conformsToType:UTTypeXML]
        || [type conformsToType:UTTypeHTML] || [type conformsToType:UTTypeDelimitedText];
}

typedef NS_ENUM(NSInteger, MenuIcon) {
    NewFileIcon, TextIcon, RichTextIcon, BlankIcon, EditorIcon
};

static void drawPage(MenuIcon icon) {
    NSColor *edge = [NSColor colorWithSRGBRed:0.38 green:0.43 blue:0.51 alpha:1];
    NSBezierPath *page = [NSBezierPath bezierPath];
    [page moveToPoint:NSMakePoint(3, 1)];
    [page lineToPoint:NSMakePoint(3, 15)];
    [page lineToPoint:NSMakePoint(9, 15)];
    [page lineToPoint:NSMakePoint(13, 11)];
    [page lineToPoint:NSMakePoint(13, 1)];
    [page closePath];
    [NSColor.whiteColor setFill];
    [page fill];
    [page moveToPoint:NSMakePoint(9, 15)];
    [page lineToPoint:NSMakePoint(9, 11)];
    [page lineToPoint:NSMakePoint(13, 11)];
    [edge setStroke];
    page.lineJoinStyle = NSLineJoinStyleRound;
    page.lineWidth = 0.75;
    [page stroke];

    if (icon == NewFileIcon) {
        NSBezierPath *badge = [NSBezierPath bezierPathWithOvalInRect:NSMakeRect(7, 0.5, 8.5, 8.5)];
        [[NSColor colorWithSRGBRed:0.04 green:0.48 blue:0.29 alpha:1] setFill];
        [badge fill];
        [NSColor.whiteColor setStroke];
        badge.lineWidth = 0.75;
        [badge stroke];
        [NSColor.whiteColor setFill];
        NSRectFill(NSMakeRect(8.5, 4, 5.5, 1.5));
        NSRectFill(NSMakeRect(10.5, 2, 1.5, 5.5));
    } else if (icon == TextIcon || icon == RichTextIcon) {
        [edge setFill];
        NSRectFill(NSMakeRect(5, 4, 4, 1));
        NSRectFill(NSMakeRect(5, 6, 6, 1));
        if (icon == RichTextIcon) {
            [[NSColor colorWithSRGBRed:0.12 green:0.4 blue:0.84 alpha:1] setFill];
        }
        NSRectFill(NSMakeRect(5, 8, 6, icon == RichTextIcon ? 2 : 1));
    }
}

// Finder receives the image across a process boundary. Send finished RGBA
// pixels so neither symbol tint nor the extension's appearance is required.
static NSImage *menuImage(MenuIcon icon) {
    NSRect rect = NSMakeRect(0, 0, 16, 16);
    NSBitmapImageRep *pixels = nil;
    if (icon == EditorIcon) {
        NSURL *url = [NSBundle.mainBundle URLForResource:@"MenuIcon" withExtension:@"png"];
        if (url) pixels = [[NSBitmapImageRep alloc] initWithData:[NSData dataWithContentsOfURL:url]];
    }
    if (!pixels) {
        pixels = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
            pixelsWide:32 pixelsHigh:32 bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES
            isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
        NSGraphicsContext *context = [NSGraphicsContext graphicsContextWithBitmapImageRep:pixels];
        if (!context) return nil;
        [NSGraphicsContext saveGraphicsState];
        NSGraphicsContext.currentContext = context;
        CGContextScaleCTM(context.CGContext, 2, 2);
        CGContextClearRect(context.CGContext, rect);
        drawPage(icon == EditorIcon ? TextIcon : icon);
        [NSGraphicsContext restoreGraphicsState];
    }
    pixels.size = rect.size;
    NSImage *image = [[NSImage alloc] initWithSize:rect.size];
    [image addRepresentation:pixels];
    image.template = NO;
    return image;
}

static NSMenuItem *item(NSString *label, SEL action, MenuIcon icon) {
    NSMenuItem *entry = [[NSMenuItem alloc] initWithTitle:label action:action keyEquivalent:@""];
    entry.image = menuImage(icon);
    return entry;
}

static BOOL canOpenSelection(NSArray<NSURL *> *urls) {
    if (!urls.count) return NO;
    for (NSURL *url in urls) if (!isText(url)) return NO;
    return YES;
}

- (NSMenu *)menuForMenuKind:(FIMenuKind)kind {
    FIFinderSyncController *controller = FIFinderSyncController.defaultController;
    NSMenu *menu = [NSMenu new];
    if (kind == FIMenuKindContextualMenuForContainer && controller.targetedURL.isFileURL) {
        NSMenuItem *parent = item(@"New File", NULL, NewFileIcon);
        NSMenu *sub = [[NSMenu alloc] initWithTitle:@"New File"];
        [sub addItem:item(@"Text File", @selector(newText:), TextIcon)];
        [sub addItem:item(@"Rich Text Document", @selector(newRich:), RichTextIcon)];
        [sub addItem:item(@"Blank Document", @selector(newBlank:), BlankIcon)];
        parent.submenu = sub;
        [menu addItem:parent];
    } else if (kind == FIMenuKindContextualMenuForItems) {
        if (!canOpenSelection(controller.selectedItemURLs)) return nil;
        NSString *name = [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleDisplayName"] ?: @"NotepadRR";
        NSString *title = [NSString stringWithFormat:@"Open with %@", name];
        [menu addItem:item(title, @selector(openText:), EditorIcon)];
    } else {
        return nil;
    }
    return menu;
}

- (void)deliver:(NSURL *)request {
    if (!request) return;
    NSURL *app = NSBundle.mainBundle.bundleURL;
    // NotepadRR.app/Contents/PlugIns/NotepadRR.appex
    for (int i = 0; i < 3; i++) app = app.URLByDeletingLastPathComponent;
    if (![app.pathExtension isEqual:@"app"]) return;
    [NSWorkspace.sharedWorkspace openURLs:@[request] withApplicationAtURL:app
        configuration:[NSWorkspaceOpenConfiguration configuration]
        completionHandler:^(NSRunningApplication *running, NSError *error) {
            if (error) {
                NRRDiscardSelection(request);
                NSLog(@"NotepadRR could not launch (%ld)", (long)error.code);
            }
        }];
}

- (void)create:(NSString *)kind {
    NSURL *folder = FIFinderSyncController.defaultController.targetedURL;
    if (!folder.isFileURL) return;
    NSURLComponents *request = [NSURLComponents new];
    request.scheme = @"nrr-new";
    request.host = kind;
    request.path = folder.path;
    [self deliver:request.URL];
}

- (IBAction)newText:(id)sender { [self create:@"text"]; }
- (IBAction)newRich:(id)sender { [self create:@"rich"]; }
- (IBAction)newBlank:(id)sender { [self create:@"blank"]; }
- (IBAction)openText:(id)sender {
    NSArray<NSURL *> *urls = FIFinderSyncController.defaultController.selectedItemURLs;
    if (!canOpenSelection(urls)) return;
    NSURL *request = NRRPublishSelection(urls);
    if (!request) {
        NSLog(@"NotepadRR could not prepare the Finder selection");
        return;
    }
    [self deliver:request];
}
@end
