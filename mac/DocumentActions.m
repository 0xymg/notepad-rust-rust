#import <AppKit/AppKit.h>
#import <CoreText/CoreText.h>
#import <PDFKit/PDFKit.h>

static NSAlert *renamePrompt(const char *title) {
    NSAlert *alert = [NSAlert new];
    alert.messageText = @"Rename File";
    alert.informativeText = @"The file stays in its current folder. Unsaved edits stay in this tab.";
    NSTextField *field = [[NSTextField alloc] initWithFrame:NSMakeRect(0, 0, 320, 24)];
    field.stringValue = [NSString stringWithUTF8String:title];
    field.accessibilityLabel = @"New filename";
    alert.accessoryView = field;
    [alert addButtonWithTitle:@"Rename"];
    [alert addButtonWithTitle:@"Cancel"];
    alert.window.initialFirstResponder = field;
    return alert;
}

void nrr_rename_dialog(const char *title, void *context, void (*reply)(void *, const char *)) {
    NSWindow *window = NSApp.keyWindow;
    if (!window || window.attachedSheet) {
        reply(context, NULL);
        return;
    }
    NSAlert *alert = renamePrompt(title);
    NSTextField *field = (NSTextField *)alert.accessoryView;
    [alert beginSheetModalForWindow:window completionHandler:^(NSModalResponse result) {
        reply(context, result == NSAlertFirstButtonReturn ? field.stringValue.UTF8String : NULL);
    }];
    [field selectText:nil];
    field.currentEditor.selectedRange = NSMakeRange(0, field.stringValue.stringByDeletingPathExtension.length);
}

// PrintSettings::render_options supplies 21 bytes. Keep the text
// layout independent of AppKit windows and printer availability.
enum { Letter, Landscape, LineNumbers, PointSize, LeftMM, RightMM, TopMM, BottomMM, Header, Footer=11, FormFeed=14, Ink=15, PaperColor=18 };
enum { NoField, FileNameField, PathField, DateField, TimeField, PageField, PageOfField, TotalField, CustomField };

static void drawLabel(CGContextRef pdf, NSString *value, NSDictionary *attributes,
                      CGFloat x, CGFloat y, CGFloat width, CGFloat alignment) {
    if (!value.length) return;
    NSAttributedString *string = [[NSAttributedString alloc] initWithString:value attributes:attributes];
    CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)string);
    if (CTLineGetTypographicBounds(line, NULL, NULL, NULL) > width) {
        NSAttributedString *ellipsis = [[NSAttributedString alloc] initWithString:@"…" attributes:attributes];
        CTLineRef token = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)ellipsis);
        CTLineRef clipped = CTLineCreateTruncatedLine(line, width, kCTLineTruncationMiddle, token);
        CFRelease(token);
        CFRelease(line);
        line = clipped;
        if (!line) return;
    }
    CGFloat start = x + CTLineGetPenOffsetForFlush(line, alignment, width);
    CGContextSetTextPosition(pdf, start, y);
    CTLineDraw(line, pdf);
    CFRelease(line);
}

static void drawFields(CGContextRef pdf, const uint8_t *fields, NSArray<NSString *> *labels,
                       NSDictionary *attributes, CGRect area, CGFloat y) {
    int used = !!fields[0] + !!fields[1] + !!fields[2];
    if (!used) return;
    CGFloat width = area.size.width / (used == 1 ? 1 : (fields[1] ? 3 : 2));
    for (int i=0; i<3; i++) {
        if (!fields[i] || fields[i] >= labels.count) continue;
        CGFloat x = area.origin.x + (area.size.width - width) * (i / 2.0);
        drawLabel(pdf, labels[fields[i]], attributes, x, y, width, i / 2.0);
    }
}

// The count and drawing passes must walk identical UTF-16 ranges. Keep
// the next break across natural page wraps to avoid rescanning long sections.
typedef struct { NSUInteger offset, end; BOOL located; } PageCursor;
static BOOL advancePage(CTFramesetterRef setter, CGPathRef bounds, NSString *text,
                        BOOL breaks, PageCursor *cursor, CTFrameRef *outFrame) {
    *outFrame = NULL;
    if (!cursor->located) {
        NSUInteger end = text.length;
        if (breaks) {
            NSRange ff = [text rangeOfString:@"\f" options:NSLiteralSearch
                                       range:NSMakeRange(cursor->offset, end-cursor->offset)];
            if (ff.location != NSNotFound) end = ff.location;
        }
        cursor->end = end;
        cursor->located = YES;
    }
    // A zero length Core Text range would include the entire remaining text.
    if (cursor->offset < cursor->end) {
        CTFrameRef frame = CTFramesetterCreateFrame(setter,
            CFRangeMake(cursor->offset, cursor->end-cursor->offset), bounds, NULL);
        if (!frame) return NO;
        CFRange visible = CTFrameGetVisibleStringRange(frame);
        if (visible.length <= 0) { CFRelease(frame); return NO; }
        cursor->offset += MIN((NSUInteger)visible.length, cursor->end-cursor->offset);
        *outFrame = frame;
    }
    if (cursor->offset == cursor->end && cursor->end < text.length) {
        cursor->offset++;
        if (cursor->offset < text.length && [text characterAtIndex:cursor->offset]=='\r') cursor->offset++;
        if (cursor->offset < text.length && [text characterAtIndex:cursor->offset]=='\n') cursor->offset++;
        cursor->located = NO;
    }
    return YES;
}

static NSUInteger countPages(CTFramesetterRef setter, CGPathRef bounds, NSString *text, BOOL breaks) {
    PageCursor cursor = {0};
    NSUInteger pages = 0;
    do {
        CTFrameRef frame;
        if (!advancePage(setter, bounds, text, breaks, &cursor, &frame)) return 0;
        if (frame) CFRelease(frame);
        pages++;
    } while (cursor.offset < text.length);
    return pages;
}

static void drawLineNumbers(CGContextRef pdf, CTFrameRef frame, NSString *text, NSDictionary *attributes,
                            CGRect body, CGFloat gutter, NSUInteger *number) {
    CFArrayRef lines = CTFrameGetLines(frame);
    CFIndex count = CFArrayGetCount(lines);
    for (CFIndex i=0; i<count; i++) {
        CTLineRef line = CFArrayGetValueAtIndex(lines, i);
        CFIndex start = CTLineGetStringRange(line).location;
        if (start < 0 || start > (CFIndex)text.length) continue;
        if (start > 0) {
            unichar prev = [text characterAtIndex:start-1];
            if (prev != '\n' && prev != '\r' && prev != '\f') continue; // continuation of a wrapped line
            if (prev == '\r' && start < (CFIndex)text.length && [text characterAtIndex:start]=='\n') continue;
        }
        CGPoint origin;
        CTFrameGetLineOrigins(frame, CFRangeMake(i,1), &origin);
        drawLabel(pdf, [@((*number)++) stringValue], attributes, body.origin.x - gutter,
                  body.origin.y + origin.y, gutter - 7, 1);
    }
}

typedef struct { uint32_t start, length, rgb; } NRRPrintRun;

static NSString *expandField(NSString *pattern, NSArray<NSString *> *values) {
    // Expand once so braces in a filename stay literal.
    NSDictionary *tokens = @{@"{file}":values[FileNameField], @"{path}":values[PathField],
        @"{date}":values[DateField], @"{time}":values[TimeField], @"{page}":values[PageField],
        @"{pages}":values[TotalField]};
    NSMutableString *result = [NSMutableString string];
    for (NSUInteger i=0; i<pattern.length;) {
        NSRange tail=NSMakeRange(i, pattern.length-i);
        NSRange open=[pattern rangeOfString:@"{" options:0 range:tail];
        if (open.location==NSNotFound) { [result appendString:[pattern substringFromIndex:i]]; break; }
        [result appendString:[pattern substringWithRange:NSMakeRange(i,open.location-i)]];
        i=open.location;
        NSString *match=nil;
        for (NSString *key in tokens) {
            if ([pattern rangeOfString:key options:NSAnchoredSearch range:NSMakeRange(i, pattern.length-i)].location==i) { match=key; break; }
        }
        [result appendString:match ? tokens[match] : @"{"];
        i+=match ? match.length : 1;
    }
    return result;
}

static NSData *renderStyledPDF(NSString *text, NSString *path, const uint8_t *opts,
    uint8_t face, const char *const *templates, const NRRPrintRun *runs, size_t runCount) {
    NSArray *fonts=@[@"Menlo-Regular",@"Monaco",@"Courier",@"Helvetica"];
    if (face>=fonts.count || (runCount && !runs)) return nil;
    if (opts[PointSize]<6 || opts[PointSize]>24) return nil;
    for (int i=LeftMM; i<=BottomMM; i++) if (opts[i]<10 || opts[i]>50) return nil;
    CGFloat width = opts[Letter] ? 612 : 595.28, height = opts[Letter] ? 792 : 841.89;
    CGRect paper = opts[Landscape] ? CGRectMake(0,0,height,width) : CGRectMake(0,0,width,height);
    CGFloat mm = 72.0 / 25.4;
    CGRect area = CGRectMake(opts[LeftMM]*mm, opts[BottomMM]*mm,
        paper.size.width - (opts[LeftMM]+opts[RightMM])*mm,
        paper.size.height - (opts[TopMM]+opts[BottomMM])*mm);
    CGFloat gutter = opts[LineNumbers] ? 54 : 0;
    CGRect body = CGRectMake(area.origin.x+gutter, area.origin.y, area.size.width-gutter, area.size.height);
    CTFontRef font = CTFontCreateWithName((__bridge CFStringRef)fonts[face], opts[PointSize], NULL);
    CGColorRef ink = CGColorCreateGenericRGB(opts[Ink]/255.,opts[Ink+1]/255.,opts[Ink+2]/255.,1);
    NSDictionary *attributes = @{(__bridge NSString *)kCTFontAttributeName: (__bridge id)font,
        (__bridge NSString *)kCTForegroundColorAttributeName: (__bridge id)ink};
    CGColorRelease(ink);
    CFRelease(font);
    CTFontRef small = CTFontCreateWithName(CFSTR("Menlo-Regular"), 8, NULL);
    NSDictionary *labels = @{(__bridge NSString *)kCTFontAttributeName: (__bridge id)small};
    CFRelease(small);
    NSDate *now = NSDate.date;
    NSString *date = [NSDateFormatter localizedStringFromDate:now dateStyle:NSDateFormatterShortStyle timeStyle:NSDateFormatterNoStyle];
    NSString *time = [NSDateFormatter localizedStringFromDate:now dateStyle:NSDateFormatterNoStyle timeStyle:NSDateFormatterShortStyle];
    NSMutableAttributedString *input = [[NSMutableAttributedString alloc] initWithString:text attributes:attributes];
    for (size_t i=0;i<runCount;i++) {
        NRRPrintRun r=runs[i];
        if ((NSUInteger)r.start+r.length>text.length) return nil;
        CGColorRef color=CGColorCreateGenericRGB(((r.rgb>>16)&255)/255.,((r.rgb>>8)&255)/255.,(r.rgb&255)/255.,1);
        [input addAttribute:(__bridge NSString *)kCTForegroundColorAttributeName value:(__bridge id)color range:NSMakeRange(r.start,r.length)];
        CGColorRelease(color);
    }
    CTFramesetterRef setter = CTFramesetterCreateWithAttributedString((__bridge CFAttributedStringRef)input);
    CGPathRef bounds = CGPathCreateWithRect(body, NULL);
    BOOL needCount = memchr(opts+Header,PageOfField,6) || memchr(opts+Header,TotalField,6) || memchr(opts+Header,CustomField,6);
    NSUInteger total = needCount ? countPages(setter,bounds,text,opts[FormFeed]) : 0;
    NSMutableData *data = [NSMutableData data];
    CGDataConsumerRef sink = CGDataConsumerCreateWithCFData((__bridge CFMutableDataRef)data);
    CGContextRef pdf = CGPDFContextCreate(sink, &paper, NULL);
    CGDataConsumerRelease(sink);
    BOOL ok = pdf != NULL && (!needCount || total);
    PageCursor cursor = {0};
    NSUInteger page = 0, number = 1;
    while (ok && (page == 0 || cursor.offset < input.length)) {
        @autoreleasepool {
            CTFrameRef frame;
            if (!advancePage(setter,bounds,text,opts[FormFeed],&cursor,&frame)) {
                ok = NO;
                break;
            }
            CGPDFContextBeginPage(pdf, NULL);
            CGContextSetTextMatrix(pdf, CGAffineTransformIdentity);
            page++;
            NSString *counter = [NSString stringWithFormat:@"%lu / %lu", (unsigned long)page, (unsigned long)total];
            NSArray *values = @[@"", path.lastPathComponent, path, date, time, @(page).stringValue, counter, @(total).stringValue];
            uint8_t fields[6];
            memcpy(fields,opts+Header,6);
            NSMutableArray *expanded=[values mutableCopy];
            for (int i=0;i<6;i++) if (fields[i]==CustomField) {
                NSString *pattern=templates && templates[i] ? [NSString stringWithUTF8String:templates[i]] : @"";
                fields[i]=(uint8_t)expanded.count;
                [expanded addObject:expandField(pattern,values)];
            }
            drawFields(pdf, fields, expanded, labels, area, CGRectGetMaxY(area)+opts[TopMM]*mm/2-3);
            if (frame) {
                if (opts[PaperColor] != 255 || opts[PaperColor+1] != 255 || opts[PaperColor+2] != 255) {
                    CGContextSaveGState(pdf);
                    CGContextSetRGBFillColor(pdf,opts[PaperColor]/255.,opts[PaperColor+1]/255.,opts[PaperColor+2]/255.,1);
                    CGContextFillRect(pdf,body);
                    CGContextRestoreGState(pdf);
                }
                CTFrameDraw(frame, pdf);
                if (gutter) drawLineNumbers(pdf,frame,text,labels,body,gutter,&number);
                CFRelease(frame);
            }
            drawFields(pdf, fields+3, expanded, labels, area, area.origin.y/2-3);
            CGPDFContextEndPage(pdf);
        }
    }
    if (pdf) {
        CGPDFContextClose(pdf);
        CGContextRelease(pdf);
    }
    CGPathRelease(bounds);
    CFRelease(setter);
    return ok ? data : nil;
}

void nrr_make_pdf(const uint8_t *bytes, size_t count, const char *path, const uint8_t *opts,
                  uint8_t face, const char *const *templates, const NRRPrintRun *runs, size_t runCount,
                  void *context, void (*reply)(void *, const uint8_t *, size_t)) {
    @autoreleasepool {
        NSString *text = [[NSString alloc] initWithBytes:bytes length:count encoding:NSUTF8StringEncoding];
        NSData *data = text ? renderStyledPDF(text, [NSString stringWithUTF8String:path], opts,face,templates,runs,runCount) : nil;
        reply(context, data.bytes, data.length);
    }
}

static NSPrintOperation *printJob(const uint8_t *bytes, size_t count, const char *title, BOOL direct) {
    PDFDocument *doc = [[PDFDocument alloc] initWithData:[NSData dataWithBytes:bytes length:count]];
    NSPrintInfo *info = [NSPrintInfo.sharedPrintInfo copy];
    if (direct) {
        info.jobDisposition = NSPrintSpoolJob;
        info.dictionary[NSPrintAllPages] = @YES;
        info.dictionary[NSPrintCopies] = @1;
        [info.dictionary removeObjectForKey:NSPrintFirstPage];
        [info.dictionary removeObjectForKey:NSPrintLastPage];
    }
    NSPrintOperation *job = [doc printOperationForPrintInfo:info
        scalingMode:kPDFPrintPageScaleDownToFit autoRotate:YES];
    job.jobTitle = [NSString stringWithUTF8String:title];
    job.showsPrintPanel = !direct;
    return job;
}

int nrr_print_pdf(const uint8_t *bytes, size_t count, const char *title, int direct) {
    NSWindow *window = NSApp.keyWindow;
    if (!window || window.attachedSheet) return 0;
    NSPrintOperation *job = printJob(bytes, count, title, direct != 0);
    if (!job) return 0;
    if (direct) {
        NSPrinter *printer = [NSPrintInfo defaultPrinter];
        if (!printer) return 0;
        job.printInfo.printer = printer;
    }
    [job runOperationModalForWindow:window delegate:nil didRunSelector:NULL contextInfo:NULL];
    return 1;
}

// Coordinate with file presenters, then recheck the original inode at the
// point of use. No permanent-delete fallback if the volume lacks a Trash.
#include <sys/stat.h>
int nrr_trash_file(const char *path, uint64_t device, uint64_t inode, int64_t seconds, int64_t nanos) {
    @autoreleasepool {
        NSFileManager *manager = NSFileManager.defaultManager;
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
        NSFileCoordinator *coordinator = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
        __block int result = 0;
        NSError *error = nil;
        [coordinator coordinateWritingItemAtURL:url options:NSFileCoordinatorWritingForDeleting
                                         error:&error byAccessor:^(NSURL *item) {
            struct stat st;
            if (strcmp(path, item.fileSystemRepresentation) != 0 ||
                lstat(item.fileSystemRepresentation, &st) != 0 || !S_ISREG(st.st_mode) ||
                st.st_nlink != 1 || (uint64_t)st.st_dev != device || st.st_ino != inode ||
                st.st_ctimespec.tv_sec != seconds || st.st_ctimespec.tv_nsec != nanos) {
                result = -1;
                return;
            }
            result = [manager trashItemAtURL:item resultingItemURL:NULL error:NULL] ? 1 : 0;
        }];
        return result;
    }
}

// Return the source representation without interpreting HTML or loading attachments.
static NSString *const nrrBinaryType = @"me.ymg.notepadrr.bytes";
static const NSUInteger maxClipboardBytes = 16 * 1024 * 1024;

static NSPasteboardItem *binaryItem(NSData *data) {
    if (!data.length || data.length > maxClipboardBytes) return nil;
    NSPasteboardItem *item = [NSPasteboardItem new];
    if (![item setData:data forType:nrrBinaryType] || ![item setData:data forType:@"public.data"]) return nil;
    NSString *text = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    if (text && !memchr(data.bytes, 0, data.length)) [item setString:text forType:NSPasteboardTypeString];
    return item;
}

int nrr_copy_binary(const uint8_t *bytes, size_t count) {
    NSPasteboardItem *item = binaryItem([NSData dataWithBytes:bytes length:count]);
    if (!item) return 0;
    NSPasteboard *board = NSPasteboard.generalPasteboard;
    [board clearContents];
    return [board writeObjects:@[item]];
}

static NSData *sourceData(NSPasteboardItem *item, int kind) {
    NSArray *types = kind == 0 ? @[NSPasteboardTypeHTML] : kind == 1 ? @[NSPasteboardTypeRTF]
        : @[nrrBinaryType, @"public.data", NSPasteboardTypeString];
    for (NSString *type in types) {
        if (![item.types containsObject:type]) continue;
        NSData *bytes = [item dataForType:type];
        if (!bytes.length || bytes.length > maxClipboardBytes) return nil;
        return bytes;
    }
    return nil;
}

void nrr_paste_source(int kind, void *context, void (*reply)(void *, const uint8_t *, size_t)) {
    for (NSPasteboardItem *item in NSPasteboard.generalPasteboard.pasteboardItems) {
        NSData *data = sourceData(item, kind);
        if (data) {
            reply(context, data.bytes, data.length);
            return;
        }
    }
    reply(context, NULL, 0);
}

static NSString *stampString(NSDate *now, int kind, NSString *format) {
    NSDateFormatter *formatter = [NSDateFormatter new];
    if (kind == 3 || kind == 4) {
        formatter.timeStyle = NSDateFormatterShortStyle;
        NSString *time = [formatter stringFromDate:now];
        formatter.timeStyle = NSDateFormatterNoStyle;
        formatter.dateStyle = kind == 3 ? NSDateFormatterShortStyle : NSDateFormatterLongStyle;
        return [NSString stringWithFormat:@"%@ %@", time, [formatter stringFromDate:now]];
    }
    if (kind == 2) {
        if (!format.length || format.length > 128 ||
            [format rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location != NSNotFound) return nil;
        formatter.locale = [NSLocale localeWithLocaleIdentifier:@"en_US_POSIX"];
        formatter.dateFormat = format;
    } else {
        formatter.dateStyle = kind == 0 ? NSDateFormatterShortStyle : NSDateFormatterLongStyle;
        formatter.timeStyle = NSDateFormatterShortStyle;
    }
    formatter.timeZone = NSTimeZone.localTimeZone;
    NSString *result = [formatter stringFromDate:now];
    return result.length && result.length <= 1024 ? result : nil;
}

void nrr_insert_date(int kind, void *context, void (*reply)(void *, const char *)) {
    if (kind != 2) {
        reply(context, stampString(NSDate.date, kind, nil).UTF8String);
        return;
    }
    NSWindow *window = NSApp.keyWindow;
    if (!window || window.attachedSheet) {
        reply(context, NULL);
        return;
    }
    NSString *key = @"NRRCustomDateFormat";
    NSAlert *prompt = [NSAlert new];
    prompt.messageText = @"Insert Date and Time";
    prompt.informativeText = @"Use a macOS date pattern such as yyyy-MM-dd HH:mm:ss. Put literal words in single quotes.";
    NSTextField *field = [[NSTextField alloc] initWithFrame:NSMakeRect(0, 0, 320, 24)];
    field.accessibilityLabel = @"Date and time format";
    field.stringValue = [NSUserDefaults.standardUserDefaults stringForKey:key] ?: @"yyyy-MM-dd HH:mm:ss";
    prompt.accessoryView = field;
    [prompt addButtonWithTitle:@"Insert"];
    [prompt addButtonWithTitle:@"Cancel"];
    prompt.window.initialFirstResponder = field;
    [prompt beginSheetModalForWindow:window completionHandler:^(NSModalResponse result) {
        NSString *stamp = nil;
        if (result == NSAlertFirstButtonReturn) {
            stamp = stampString(NSDate.date, kind, field.stringValue);
            if (stamp) [NSUserDefaults.standardUserDefaults setObject:field.stringValue forKey:key];
            else stamp = @"";
        }
        reply(context, stamp.UTF8String);
    }];
    [field selectText:nil];
}

// The editor passes its own content view. A sheet or a second window may be key.
int nrr_set_floating(void *contentView, int floating) {
    NSView *view = (__bridge NSView *)contentView;
    NSWindow *window = view.window;
    if (!window) return 0;
    NSWindowLevel level = floating ? NSFloatingWindowLevel : NSNormalWindowLevel;
    window.level = level;
    return window.level == level;
}

static NSString *nrrBuild(void) {
    return [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleVersion"] ?: @"dev";
}

static NSDictionary<NSAboutPanelOptionKey, id> *aboutOptions(NSString *version, BOOL turkish) {
    NSString *description = turkish
        ? @"Notepad++ deneyimini Rust ile macOS’a taşıyan bağımsız bir proje."
        : @"An independent project bringing the Notepad++ experience to macOS in Rust.";
    NSMutableAttributedString *credits = [[NSMutableAttributedString alloc] initWithString:
        [description stringByAppendingString:@"\n\nMIT · github.com/0xymg/notepadrr"]];
    [credits addAttribute:NSLinkAttributeName value:[NSURL URLWithString:@"https://github.com/0xymg/notepadrr"]
                    range:[credits.string rangeOfString:@"github.com/0xymg/notepadrr"]];
    return @{NSAboutPanelOptionApplicationName: @"NotepadRR",
             NSAboutPanelOptionApplicationVersion: version,
             NSAboutPanelOptionVersion: nrrBuild(),
             NSAboutPanelOptionCredits: credits};
}

void nrr_show_about(const char *version, int turkish) {
    [NSApp orderFrontStandardAboutPanelWithOptions:aboutOptions([NSString stringWithUTF8String:version], turkish)];
}

// Only include application capabilities and system version. Never list user files.
static BOOL bundledExtension(NSString *name) {
    NSURL *url = [NSBundle.mainBundle.builtInPlugInsURL URLByAppendingPathComponent:name];
    return url && [NSFileManager.defaultManager fileExistsAtPath:url.path];
}

static NSString *diagnosticReport(NSString *version, NSUInteger modes, NSUInteger encodings, BOOL syntax, BOOL turkish) {
    NSOperatingSystemVersion os = NSProcessInfo.processInfo.operatingSystemVersion;
#if defined(__arm64__)
    NSString *architecture = @"arm64";
#else
    NSString *architecture = @"x86_64";
#endif
    return [NSString stringWithFormat:
        @"NotepadRR %@ (build %@)\nmacOS %ld.%ld.%ld · %@\nUI: %@\nSyntax highlighting: %@\nLanguage modes: %lu\nEncodings: %lu\nFinder extension bundled: %@\nQuick Look extension bundled: %@",
        version, nrrBuild(), (long)os.majorVersion, (long)os.minorVersion, (long)os.patchVersion,
        architecture, turkish ? @"tr" : @"en", syntax ? @"on" : @"off", (unsigned long)modes, (unsigned long)encodings,
        bundledExtension(@"NotepadRR.appex") ? @"yes" : @"no",
        bundledExtension(@"NotepadRRPreview.appex") ? @"yes" : @"no"];
}

void nrr_show_debug(const char *version, size_t modes, size_t encodings, int syntax, int turkish) {
    NSWindow *owner = NSApp.keyWindow;
    if (!owner || owner.attachedSheet) return;
    NSString *report = diagnosticReport([NSString stringWithUTF8String:version], modes, encodings, syntax, turkish);
    NSAlert *alert = [NSAlert new];
    alert.messageText = turkish ? @"Hata Ayıklama Bilgileri" : @"Debug Info";
    alert.informativeText = report;
    [alert addButtonWithTitle:turkish ? @"Tamam" : @"OK"];
    [alert addButtonWithTitle:turkish ? @"Panoya Kopyala" : @"Copy to Clipboard"];
    [alert beginSheetModalForWindow:owner completionHandler:^(NSModalResponse result) {
        if (result != NSAlertSecondButtonReturn) return;
        NSPasteboard *board = NSPasteboard.generalPasteboard;
        [board clearContents];
        [board setString:report forType:NSPasteboardTypeString];
    }];
}

// Use the filesystem representation throughout. No shell or URL parsing of file names.
void nrr_choose_document(const char *directory, void *context, void (*reply)(void *, const char *)) {
    NSWindow *window = NSApp.keyWindow;
    NSOpenPanel *panel = NSOpenPanel.openPanel;
    if (!window || window.attachedSheet || !panel) { reply(context, NULL); return; }
    panel.canChooseDirectories = NO;
    panel.canChooseFiles = YES;
    panel.resolvesAliases = NO;
    if (directory) panel.directoryURL = [NSURL fileURLWithFileSystemRepresentation:directory isDirectory:YES relativeToURL:nil];
    [panel beginSheetModalForWindow:window completionHandler:^(NSModalResponse result) {
        reply(context, result == NSModalResponseOK ? panel.URL.fileSystemRepresentation : NULL);
    }];
}

static int viewerStatus(NSURL *application, NSString *identifier) {
    if (!application) return 1;
    if ([identifier isEqualToString:@"me.ymg.notepadrr"] ||
        [identifier isEqualToString:NSBundle.mainBundle.bundleIdentifier] ||
        [application.URLByResolvingSymlinksInPath isEqual:NSBundle.mainBundle.bundleURL.URLByResolvingSymlinksInPath]) return 2;
    return 0;
}

void nrr_launch_document(const char *path, const char *browser, void *context, void (*reply)(void *, int)) {
    NSURL *file = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
    NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
    NSURL *app = browser ? [workspace URLForApplicationWithBundleIdentifier:[NSString stringWithUTF8String:browser]]
                         : [workspace URLForApplicationToOpenURL:file];
    int status = viewerStatus(app, app ? [NSBundle bundleWithURL:app].bundleIdentifier : nil);
    if (status) { reply(context, status); return; }
    [workspace openURLs:@[file] withApplicationAtURL:app configuration:NSWorkspaceOpenConfiguration.configuration
       completionHandler:^(NSRunningApplication *running, NSError *error) {
           reply(context, running && !error ? 0 : 3);
       }];
}
