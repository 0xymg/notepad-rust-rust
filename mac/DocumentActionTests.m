#import "DocumentActions.m"
#include <assert.h>

static void receivePDF(void *context, const uint8_t *bytes, size_t count) {
    assert(bytes && count > 4 && !memcmp(bytes, "%PDF", 4));
    NSMutableData *copy = (__bridge NSMutableData *)context;
    [copy appendBytes:bytes length:count];
}

static PDFDocument *check(NSString *input) {
    NSData *utf8 = [input dataUsingEncoding:NSUTF8StringEncoding];
    NSMutableData *result = [NSMutableData data];
    nrr_make_pdf(utf8.bytes, utf8.length, (__bridge void *)result, receivePDF);
    PDFDocument *doc = [[PDFDocument alloc] initWithData:result];
    assert(doc && doc.pageCount > 0);
    return doc;
}

static BOOL firstRunIsRTL(CTWritingDirection direction) {
    CTParagraphStyleSetting setting = {
        kCTParagraphStyleSpecifierBaseWritingDirection, sizeof(direction), &direction
    };
    CTParagraphStyleRef style = CTParagraphStyleCreate(&setting, 1);
    NSAttributedString *text = [[NSAttributedString alloc] initWithString:@"abc שלום"
        attributes:@{(__bridge NSString *)kCTParagraphStyleAttributeName: (__bridge id)style}];
    CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)text);
    CFArrayRef runs = CTLineGetGlyphRuns(line);
    assert(CFArrayGetCount(runs) >= 2);
    CTRunRef first = CFArrayGetValueAtIndex(runs, 0);
    BOOL rtl = (CTRunGetStatus(first) & kCTRunStatusRightToLeft) != 0;
    CFRelease(line);
    CFRelease(style);
    return rtl;
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        assert(!firstRunIsRTL(kCTWritingDirectionLeftToRight));
        assert(firstRunIsRTL(kCTWritingDirectionRightToLeft));
        NSLog(@"Core Text mixed Hebrew and Latin run order passed");
        assert(!nrr_set_floating(NULL, 1));
        NSWindow *testWindow = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 480, 320)
            styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:YES];
        void *view = (__bridge void *)testWindow.contentView;
        assert(nrr_set_floating(view, 1) && testWindow.level == NSFloatingWindowLevel);
        assert(nrr_set_floating(view, 0) && testWindow.level == NSNormalWindowLevel);
        NSLog(@"Window-level toggle passed");
        NSDictionary *options = aboutOptions(@"1.0.0-rc.1", NO);
        assert([options[NSAboutPanelOptionApplicationVersion] isEqual:@"1.0.0-rc.1"]);
        assert([options[NSAboutPanelOptionApplicationName] isEqual:@"NotepadRR"]);
        NSString *debug = diagnosticReport(@"1.0.0-rc.1", 171, 53, YES, YES);
        assert([debug containsString:@"NotepadRR 1.0.0-rc.1"] && [debug containsString:@"UI: tr"]);
        assert([debug containsString:@"Encodings: 53"] && ![debug containsString:NSHomeDirectory()]);
        NSLog(@"About panel and diagnostic report passed");
        NSDate *now = NSDate.date;
        assert(stampString(now, 0, nil).length && stampString(now, 1, nil).length);
        assert(stampString(now, 2, @"yyyy-MM-dd HH:mm:ss").length == 19);
        assert(!stampString(now, 2, @"") && !stampString(now, 2, @"a\nb"));
        const uint8_t raw[] = {0, 1, 0xff, 0x7f, 0};
        NSData *bin = [NSData dataWithBytes:raw length:sizeof(raw)];
        NSPasteboardItem *item = binaryItem(bin);
        if (item) {
            assert([sourceData(item, 2) isEqual:bin]);
            assert(!sourceData(item, 0) && !sourceData(item, 1));
            NSData *html = [@"<b>İzmir</b>" dataUsingEncoding:NSUTF8StringEncoding];
            NSData *rtf = [@"{\\rtf1 hello}" dataUsingEncoding:NSUTF8StringEncoding];
            assert([item setData:html forType:NSPasteboardTypeHTML]);
            assert([item setData:rtf forType:NSPasteboardTypeRTF]);
            assert([sourceData(item, 0) isEqual:html] && [sourceData(item, 1) isEqual:rtf]);
            assert([sourceData(item, 2) isEqual:bin]);
            NSData *wide = [@"<b>東京</b>" dataUsingEncoding:NSUTF16StringEncoding];
            NSData *legacy = [@"{\\rtf1\\ansi\\ansicpg1254 İzmir}" dataUsingEncoding:NSWindowsCP1254StringEncoding];
            assert(wide && legacy);
            NSPasteboardItem *sources = [NSPasteboardItem new];
            assert([sources setData:wide forType:NSPasteboardTypeHTML]);
            assert([sources setData:legacy forType:NSPasteboardTypeRTF]);
            assert([sourceData(sources, 0) isEqual:wide] && [sourceData(sources, 1) isEqual:legacy]);
            NSLog(@"HTML, RTF, UTF-16, Windows-1254 and binary representations passed");
        } else {
            NSLog(@"Pasteboard items unavailable");
        }
        NSAlert *prompt = renamePrompt("İzmir.md");
        assert([[(NSTextField *)prompt.accessoryView stringValue] isEqual:@"İzmir.md"]);
        assert(prompt.buttons.count == 2);
        assert(check(@"").pageCount == 1);
        NSString *text = @"İstanbul, çığ ve şeker\r\nHello 🦀\n<script>alert(1)</script>";
        PDFDocument *small = check(text);
        assert(small.pageCount == 1 && [small.string containsString:@"İstanbul"]);
        assert([small.string containsString:@"<script>"]);
        NSMutableString *lines = [NSMutableString string];
        for (int i = 0; i < 250; i++) [lines appendFormat:@"row-%03d-end\r\n", i];
        PDFDocument *multi = check(lines);
        assert(multi.pageCount > 1);
        NSString *rendered = multi.string;
        for (int i = 0; i < 250; i++) {
            NSString *key = [NSString stringWithFormat:@"row-%03d-end", i];
            assert([rendered componentsSeparatedByString:key].count == 2);
        }
        NSString *longLine = [@"" stringByPaddingToLength:20000 withString:@"x" startingAtIndex:0];
        PDFDocument *wrapped = check([longLine stringByAppendingString:@"\nENDMARK"]);
        assert(wrapped.pageCount > 1 && [wrapped.string containsString:@"ENDMARK"]);
        NSData *bytes = multi.dataRepresentation;
        NSPrintOperation *job = printJob(bytes.bytes, bytes.length, "Document.txt", NO);
        assert(job && job.showsPrintPanel && [job.jobTitle isEqual:@"Document.txt"]);
        NSPrintOperation *direct = printJob(bytes.bytes, bytes.length, "Immediate.txt", YES);
        assert(direct && !direct.showsPrintPanel);
        assert([direct.printInfo.jobDisposition isEqual:NSPrintSpoolJob]);
        assert([direct.printInfo.dictionary[NSPrintAllPages] boolValue]);
        assert([direct.printInfo.dictionary[NSPrintCopies] integerValue] == 1);
        assert(job.showsPrintPanel);
        NSLog(@"Print Now configuration passed without submitting a job");
        NSLog(@"Rename prompt, print job, searchable PDF, Unicode, empty page, line wrapping and pagination passed");
    }
}
