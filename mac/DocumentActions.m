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

static NSPrintOperation *printJob(const uint8_t *bytes, size_t count, const char *title) {
    PDFDocument *doc = [[PDFDocument alloc] initWithData:[NSData dataWithBytes:bytes length:count]];
    NSPrintOperation *job = [doc printOperationForPrintInfo:[NSPrintInfo.sharedPrintInfo copy]
        scalingMode:kPDFPrintPageScaleDownToFit autoRotate:YES];
    job.jobTitle = [NSString stringWithUTF8String:title];
    job.showsPrintPanel = YES;
    return job;
}

int nrr_print_pdf(const uint8_t *bytes, size_t count, const char *title) {
    NSWindow *window = NSApp.keyWindow;
    if (!window || window.attachedSheet) return 0;
    NSPrintOperation *job = printJob(bytes, count, title);
    if (!job) return 0;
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
