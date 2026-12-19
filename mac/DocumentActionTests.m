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

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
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
        NSPrintOperation *job = printJob(bytes.bytes, bytes.length, "Document.txt");
        assert(job && job.showsPrintPanel && [job.jobTitle isEqual:@"Document.txt"]);
        NSLog(@"Rename prompt, print job, searchable PDF, Unicode, empty page, line wrapping and pagination passed");
    }
}
