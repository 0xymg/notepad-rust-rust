#import <AppKit/AppKit.h>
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

static BOOL isText(NSURL *url) {
    if (!url.isFileURL || url.hasDirectoryPath) return NO;
    UTType *type = [UTType typeWithFilenameExtension:url.pathExtension];
    return [type conformsToType:UTTypePlainText] || [type conformsToType:UTTypeSourceCode]
        || [type conformsToType:UTTypeJSON] || [type conformsToType:UTTypeXML]
        || [type conformsToType:UTTypeHTML] || [type conformsToType:UTTypeDelimitedText]
        || [@[@"txt", @"text", @"csv", @"tsv", @"json", @"jsonl", @"xml", @"html", @"htm",
              @"c", @"h", @"cpp", @"hpp", @"m", @"mm", @"swift", @"java", @"cs",
              @"md", @"markdown", @"log", @"conf", @"cfg", @"ini", @"env", @"yaml", @"yml",
              @"toml", @"rs", @"sql", @"sh", @"js", @"ts", @"jsx", @"tsx", @"css",
              @"vue", @"svelte", @"go", @"kt", @"lua", @"py", @"rb", @"diff", @"patch"]
            containsObject:url.pathExtension.lowercaseString]
        || [@[@"Makefile", @"Dockerfile", @"README", @"LICENSE", @".gitignore", @".env"]
            containsObject:url.lastPathComponent];
}

static NSAppearance *menuAppearance(void) {
    // Finder Sync can run without an NSApplication or a drawing view.
    // In that case AppKit can report Aqua even on a dark desktop.
    if (NSApp.effectiveAppearance) return NSApp.effectiveAppearance;
    NSString *style = [NSUserDefaults.standardUserDefaults stringForKey:@"AppleInterfaceStyle"];
    if ([style isEqualToString:@"Dark"]) return [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    return NSAppearance.currentDrawingAppearance;
}

static NSMenuItem *item(NSString *label, SEL action, NSString *symbol) {
    NSMenuItem *entry = [[NSMenuItem alloc] initWithTitle:label action:action keyEquivalent:@""];
    // Resolve the color before Finder serializes the icon. A template alone
    // can arrive as black pixels without the information needed to tint it.
    [menuAppearance() performAsCurrentDrawingAppearance:^{
        NSImage *glyph = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:label];
        NSColor *ink = [NSColor.labelColor colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
        NSImageSymbolConfiguration *palette =
            [NSImageSymbolConfiguration configurationWithPaletteColors:@[ink, ink, ink]];
        entry.image = [glyph imageWithSymbolConfiguration:palette];
    }];
    return entry;
}

- (NSMenu *)menuForMenuKind:(FIMenuKind)kind {
    FIFinderSyncController *controller = FIFinderSyncController.defaultController;
    NSMenu *menu = [NSMenu new];
    if (kind == FIMenuKindContextualMenuForContainer && controller.targetedURL.isFileURL) {
        NSMenuItem *parent = item(@"New File", NULL, @"doc.badge.plus");
        NSMenu *sub = [[NSMenu alloc] initWithTitle:@"New File"];
        [sub addItem:item(@"Text File", @selector(newText:), @"doc.text")];
        [sub addItem:item(@"Rich Text Document", @selector(newRich:), @"doc.richtext")];
        [sub addItem:item(@"Blank Document", @selector(newBlank:), @"doc")];
        parent.submenu = sub;
        [menu addItem:parent];
    } else if (kind == FIMenuKindContextualMenuForItems) {
        NSArray<NSURL *> *urls = controller.selectedItemURLs;
        if (!urls.count) return nil;
        for (NSURL *url in urls) if (!isText(url)) return nil;
        NSString *name = [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleDisplayName"] ?: @"NotepadRR";
        NSString *title = [NSString stringWithFormat:@"Open with %@", name];
        [menu addItem:item(title, @selector(openText:), @"square.and.pencil")];
    } else {
        return nil;
    }
    return menu;
}

- (void)deliver:(NSArray<NSURL *> *)urls {
    if (!urls.count) return;
    NSURL *app = NSBundle.mainBundle.bundleURL;
    // NotepadRR.app/Contents/PlugIns/NotepadRR.appex
    for (int i = 0; i < 3; i++) app = app.URLByDeletingLastPathComponent;
    if (![app.pathExtension isEqual:@"app"]) return;
    [NSWorkspace.sharedWorkspace openURLs:urls withApplicationAtURL:app
        configuration:[NSWorkspaceOpenConfiguration configuration]
        completionHandler:^(NSRunningApplication *running, NSError *error) {
            if (error) NSLog(@"NotepadRR could not launch (%ld)", (long)error.code);
        }];
}

- (void)create:(NSString *)kind {
    NSURL *folder = FIFinderSyncController.defaultController.targetedURL;
    if (!folder.isFileURL) return;
    NSURLComponents *request = [NSURLComponents new];
    request.scheme = @"nrr-new";
    request.host = kind;
    request.path = folder.path;
    if (request.URL) [self deliver:@[request.URL]];
}

- (IBAction)newText:(id)sender { [self create:@"text"]; }
- (IBAction)newRich:(id)sender { [self create:@"rich"]; }
- (IBAction)newBlank:(id)sender { [self create:@"blank"]; }
- (IBAction)openText:(id)sender {
    [self deliver:FIFinderSyncController.defaultController.selectedItemURLs];
}
@end
