#import "FinderSync.m"
#import <assert.h>

// Finder can decode a menu under a different appearance from its extension.
static NSData *checkImage(MenuIcon icon) {
    NSData *archive = [NSKeyedArchiver archivedDataWithRootObject:menuImage(icon)
        requiringSecureCoding:YES error:NULL];
    NSImage *image = [NSKeyedUnarchiver unarchivedObjectOfClass:NSImage.class
        fromData:archive error:NULL];
    assert(image && !image.isTemplate && NSEqualSizes(image.size, NSMakeSize(16, 16)));
    NSBitmapImageRep *pixels = [NSBitmapImageRep imageRepWithData:image.TIFFRepresentation];
    assert(pixels.pixelsWide == 32 && pixels.pixelsHigh == 32);
    int light = 0, dark = 0;
    for (NSInteger y = 0; y < pixels.pixelsHigh; y++) {
        for (NSInteger x = 0; x < pixels.pixelsWide; x++) {
            NSColor *color = [[pixels colorAtX:x y:y] colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
            if (color.alphaComponent < 0.7) continue;
            if (color.redComponent > 0.85 && color.greenComponent > 0.85 && color.blueComponent > 0.85) light++;
            if (color.greenComponent < 0.65) dark++;
        }
    }
    // Require both a light surface and dark details after serialization.
    assert(light > 100 && dark > 50);
    return [pixels representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
}

static void checkSelection(void) {
    NSURL *folder = [NSURL fileURLWithPath:@"/tmp" isDirectory:YES];
    NSURL *txt = [folder URLByAppendingPathComponent:@"Preview-İzmir.txt" isDirectory:NO];
    NSURL *csv = [folder URLByAppendingPathComponent:@"Example.csv" isDirectory:NO];
    NSURL *png = [folder URLByAppendingPathComponent:@"image.png" isDirectory:NO];
    assert(canOpenSelection(@[txt]));
    assert(canOpenSelection(@[csv]));
    assert(canOpenSelection(@[txt, csv]));
    assert(!canOpenSelection(@[]));
    assert(!canOpenSelection(@[txt, png]));
    assert(!canOpenSelection(@[folder]));
}

int main(void) {
    @autoreleasepool {
        checkSelection();
        NSLog(@"Finder text selection eligibility passed");
        for (NSString *name in @[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]) {
            [[NSAppearance appearanceNamed:name] performAsCurrentDrawingAppearance:^{
                NSMutableSet *icons = [NSMutableSet set];
                for (MenuIcon icon = NewFileIcon; icon <= EditorIcon; icon++) {
                    [icons addObject:checkImage(icon)];
                }
                // A missing bundled app icon falls back to the text document.
                assert(icons.count == 5);
                NSLog(@"%@ passed for all five Finder icons", name);
            }];
        }
    }
}
