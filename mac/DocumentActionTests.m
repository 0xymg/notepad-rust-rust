#import "DocumentActions.m"
#import "Updates.m"
#import <CFNetwork/CFNetwork.h>
#include <assert.h>

static void receivePDF(void *context, const uint8_t *bytes, size_t count) {
    assert(bytes && count > 4 && !memcmp(bytes, "%PDF", 4));
    NSMutableData *copy = (__bridge NSMutableData *)context;
    [copy appendBytes:bytes length:count];
}

static PDFDocument *check(NSString *input) {
    NSData *utf8 = [input dataUsingEncoding:NSUTF8StringEncoding];
    NSMutableData *result = [NSMutableData data];
    const uint8_t opts[] = {0,0,0,10,15,15,17,17,0,0,0,0,5,0,0,0,0,0,255,255,255};
    nrr_make_pdf(utf8.bytes, utf8.length, "/private/hidden.txt", opts, 0,NULL,NULL,0, (__bridge void *)result, receivePDF);
    PDFDocument *doc = [[PDFDocument alloc] initWithData:result];
    assert(doc && doc.pageCount > 0);
    return doc;
}

// Check the actual PDF pixels, including a white margin outside the text area.
static void checkPrintColors(PDFDocument *doc) {
    CGPDFPageRef page = [doc pageAtIndex:0].pageRef;
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGContextRef ctx = CGBitmapContextCreate(NULL,600,850,8,600*4,space,
        kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(space);
    assert(ctx);
    CGContextSetRGBFillColor(ctx,1,1,1,1);
    CGContextFillRect(ctx,CGRectMake(0,0,600,850));
    CGContextDrawPDFPage(ctx,page);
    const uint8_t *pixels=CGBitmapContextGetData(ctx);
    assert(pixels[0]==255 && pixels[1]==255 && pixels[2]==255);
    const uint8_t *middle=pixels+(425*600+300)*4;
    assert(middle[0]<65 && middle[1]<65 && middle[2]<65);
    BOOL ink=NO, syntax=NO;
    for (int y=70;y<785;y++) {
        for (int x=110;x<520;x++) {
            const uint8_t *p=pixels+(y*600+x)*4;
            ink |= p[0]>175 && p[1]>175 && p[2]>175;
            syntax |= p[0]>160 && p[1]<80 && p[2]<80;
        }
    }
    assert(ink && syntax);
    CGContextRelease(ctx);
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

static NSData *renderPDF(NSString *text, NSString *path, const uint8_t *opts) {
    return renderStyledPDF(text,path,opts,0,NULL,NULL,0);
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
        assert(stampString(now, 3, nil).length && stampString(now, 4, nil).length);
        assert(viewerStatus(nil,nil)==1);
        NSURL *other=[NSURL fileURLWithPath:@"/Applications/Safari.app"];
        assert(viewerStatus(other,@"com.apple.Safari")==0);
        assert(viewerStatus(other,@"me.ymg.notepadrr")==2);
        assert(viewerStatus(NSBundle.mainBundle.bundleURL,nil)==2);
        NSDictionary *proxy=updateConfiguration("localhost",3128).connectionProxyDictionary;
        assert([proxy[@"HTTPSProxy"] isEqual:@"localhost"] && [proxy[@"HTTPSPort"] intValue]==3128 && [proxy[@"HTTPSEnable"] boolValue]);
        NSURL *endpoint=[NSURL URLWithString:@"https://api.github.com/repos/0xymg/notepadrr/releases/latest"];
        NSArray *routes=CFBridgingRelease(CFNetworkCopyProxiesForURL((__bridge CFURLRef)endpoint,(__bridge CFDictionaryRef)proxy));
        NSDictionary *first=routes.firstObject;
        assert([first[(__bridge NSString *)kCFProxyHostNameKey] isEqual:@"localhost"]);
        assert([first[(__bridge NSString *)kCFProxyPortNumberKey] intValue]==3128);
        assert(!updateConfiguration(NULL,0).connectionProxyDictionary[@"HTTPSEnable"]);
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
        assert(![rendered containsString:@"hidden.txt"]);
        uint8_t settings[] = {1,1,1,16,12,16,15,18,FileNameField,0,PageOfField,0,0,TotalField,0,0,0,0,255,255,255};
        uint8_t styled[]={1,1,1,16,12,16,15,18,CustomField,0,0,0,0,CustomField,0,0,0,0,255,255,255};
        const char *templates[]={"Report {file}",NULL,NULL,NULL,NULL,"Sheet {page} of {pages}"};
        NRRPrintRun runs[]={{0,3,0xCC3300}};
        for (uint8_t face=0;face<4;face++){
            PDFDocument *pdf=[[PDFDocument alloc] initWithData:renderStyledPDF(lines,@"X{page}.txt",styled,face,templates,runs,1)];
            assert(pdf.pageCount>1);
            NSString *first=[pdf pageAtIndex:0].string;
            assert([first containsString:@"Report X{page}.txt"]);
            assert(([first containsString:[NSString stringWithFormat:@"Sheet 1 of %lu",(unsigned long)pdf.pageCount]]));
        }
        assert(!renderStyledPDF(@"x",@"x",styled,0,templates,runs,1));
        NSLog(@"Four PDF fonts, custom fields, syntax runs and pagination passed");
        uint8_t breaks[] = {0,0,1,10,15,15,17,17,0,0,0,0,PageOfField,0,1,240,240,240,16,24,32};
        NSString *ff = @"Alpha🦀\f\r\nBeta\f\fDelta\f";
        PDFDocument *pages = [[PDFDocument alloc] initWithData:renderPDF(ff,@"ff.txt",breaks)];
        assert(pages.pageCount == 4);
        assert([[pages pageAtIndex:0].string containsString:@"Alpha"]);
        assert(![[pages pageAtIndex:0].string containsString:@"Beta"]);
        assert([[pages pageAtIndex:1].string containsString:@"Beta"]);
        assert([[pages pageAtIndex:2].string containsString:@"3 / 4"]);
        assert([[pages pageAtIndex:3].string containsString:@"Delta"]);
        PDFDocument *leading = [[PDFDocument alloc] initWithData:renderPDF(@"\fFirst",@"ff.txt",breaks)];
        assert(leading.pageCount == 2 && [[leading pageAtIndex:1].string containsString:@"First"]);
        PDFDocument *flow = [[PDFDocument alloc] initWithData:renderPDF([longLine stringByAppendingString:@"\fAfter"],@"ff.txt",breaks)];
        assert(flow.pageCount == wrapped.pageCount+1);
        assert([[flow pageAtIndex:flow.pageCount-1].string containsString:@"After"]);
        breaks[3]=22;
        NRRPrintRun red[]={{0,3,0xff0000}};
        checkPrintColors([[PDFDocument alloc] initWithData:renderStyledPDF(@"Red White",@"colors.txt",breaks,0,NULL,red,1)]);
        NSLog(@"PDF paper, syntax, foreground and margin colors passed");
        breaks[14]=0;
        assert([[[PDFDocument alloc] initWithData:renderPDF(ff,@"ff.txt",breaks)] pageCount]==1);
        NSLog(@"Manual page breaks, wrapping, consecutive FF, CRLF and page totals passed");
        PDFDocument *custom = [[PDFDocument alloc] initWithData:renderPDF(lines,@"/private/İzmir.md",settings)];
        assert(custom.pageCount > multi.pageCount);
        for (NSUInteger i=0;i<custom.pageCount;i++) {
            PDFPage *p=[custom pageAtIndex:i];
            CGRect rect=[p boundsForBox:kPDFDisplayBoxMediaBox];
            assert(rect.size.width==792 && rect.size.height==612);
            assert([p.string containsString:@"İzmir.md"] && ![p.string containsString:@"/private/"]);
            NSString *counter=[NSString stringWithFormat:@"%lu / %lu",(unsigned long)i+1,(unsigned long)custom.pageCount];
            assert([p.string containsString:counter]);
        }
        assert([custom.string containsString:@"row-249-end"]);
        settings[Header]=PathField;
        settings[Header+2]=0;
        settings[Footer+2]=0;
        PDFDocument *numbered=[[PDFDocument alloc] initWithData:renderPDF(@"abc\r\ndef\nghi",@"/tmp/test.md",settings)];
        assert([numbered.string containsString:@"/tmp/test.md"]);
        for (NSString *label in @[@"1",@"2",@"3"]) {
            assert([numbered.string componentsSeparatedByString:label].count == 2);
        }
        settings[Header]=0;
        NSString *continued=[longLine stringByAppendingString:@"\r\nend"];
        PDFDocument *logical=[[PDFDocument alloc] initWithData:renderPDF(continued,@"hidden.txt",settings)];
        assert(logical.pageCount > 1);
        assert([logical.string componentsSeparatedByString:@"1"].count == 2);
        assert([logical.string componentsSeparatedByString:@"2"].count == 2);
        assert(![logical.string containsString:@"3"]);
        assert(![logical.string containsString:@"hidden.txt"]);
        settings[LeftMM]=90;
        assert(renderPDF(@"text",@"bad.txt",settings)==nil);
        NSLog(@"Letter landscape, header, footer, line numbers and page totals passed");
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
