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

// Use one paginated, searchable document for both PDF export and the print
// panel. This runs on a worker and never reads the source file from disk.
static NSData *renderPDF(NSString *text) {
    CGRect paper = CGRectMake(0, 0, 595.28, 841.89); // A4 in points
    CGRect body = CGRectInset(paper, 42, 48);
    CTFontRef font = CTFontCreateWithName(CFSTR("Menlo-Regular"), 10, NULL);
    NSDictionary *attributes = @{(__bridge NSString *)kCTFontAttributeName: (__bridge id)font};
    CFRelease(font);
    NSAttributedString *input = [[NSAttributedString alloc] initWithString:text attributes:attributes];
    CTFramesetterRef setter = CTFramesetterCreateWithAttributedString((__bridge CFAttributedStringRef)input);
    CGPathRef bounds = CGPathCreateWithRect(body, NULL);
    NSMutableData *data = [NSMutableData data];
    CGDataConsumerRef sink = CGDataConsumerCreateWithCFData((__bridge CFMutableDataRef)data);
    CGContextRef pdf = CGPDFContextCreate(sink, &paper, NULL);
    CGDataConsumerRelease(sink);
    BOOL ok = pdf != NULL;
    CFIndex offset = 0;
    NSUInteger page = 0;
    while (ok && (page == 0 || offset < (CFIndex)input.length)) {
        @autoreleasepool {
            CTFrameRef frame = CTFramesetterCreateFrame(setter, CFRangeMake(offset, 0), bounds, NULL);
            CFRange range = CTFrameGetVisibleStringRange(frame);
            if (!range.length && input.length) {
                CFRelease(frame);
                ok = NO;
                break;
            }
            CGPDFContextBeginPage(pdf, NULL);
            CGContextSetTextMatrix(pdf, CGAffineTransformIdentity);
            CTFrameDraw(frame, pdf);
            CFRelease(frame);
            NSString *number = [NSString stringWithFormat:@"%lu", (unsigned long)++page];
            NSAttributedString *footer = [[NSAttributedString alloc] initWithString:number attributes:attributes];
            CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)footer);
            CGContextSetTextPosition(pdf, (paper.size.width - CTLineGetTypographicBounds(line, NULL, NULL, NULL)) / 2, 23);
            CTLineDraw(line, pdf);
            CFRelease(line);
            CGPDFContextEndPage(pdf);
            offset += range.length;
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

void nrr_make_pdf(const uint8_t *bytes, size_t count, void *context,
                  void (*reply)(void *, const uint8_t *, size_t)) {
    @autoreleasepool {
        NSString *text = [[NSString alloc] initWithBytes:bytes length:count encoding:NSUTF8StringEncoding];
        NSData *data = text ? renderPDF(text) : nil;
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
