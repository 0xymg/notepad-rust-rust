#import <QuickLookUI/QLPreviewProvider.h>
#import <QuickLookUI/QLPreviewReply.h>
#import <QuickLookUI/QLPreviewingController.h>
#import "TextPreview.h"
#include <assert.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

@interface TestRequest : NSObject
@property(copy) NSURL *fileURL;
@end
@implementation TestRequest
@end

static NSData *utf8(NSString *text) {
    return [text dataUsingEncoding:NSUTF8StringEncoding];
}

static NSString *preview(NSURL *url, NSData *fixture) {
    assert([fixture writeToURL:url atomically:NO]);
    NSError *error = nil;
    NSData *result = NRRPreviewData(url, &error);
    assert(result && !error);
    return [[NSString alloc] initWithData:result encoding:NSUTF8StringEncoding];
}

static void rejected(NSURL *url) {
    NSError *error = nil;
    assert(!NRRPreviewData(url, &error) && error);
}

static int compare(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

static void measure(NSURL *url, const char *label) {
    enum { count = 201 };
    uint64_t samples[count];
    assert(NRRPreviewData(url, NULL));
    for (int i = 0; i < count; i++) {
        @autoreleasepool {
            uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
            NSData *data = NRRPreviewData(url, NULL);
            samples[i] = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start;
            assert(data.length && data.length < NRRPreviewLimit + 128);
        }
    }
    qsort(samples, count, sizeof(uint64_t), compare);
    printf("%s warm read and decode, median %.3f ms, p95 %.3f ms\n",
           label, samples[100] / 1e6, samples[190] / 1e6);
}

int main(int argc, char **argv) {
    @autoreleasepool {
        assert(argc == 3);
        NSURL *folder = [NSURL fileURLWithPath:@(argv[1]) isDirectory:YES];
        NSURL *url = [folder URLByAppendingPathComponent:@"test.txt"];
        NSDictionary *info = [NSDictionary dictionaryWithContentsOfFile:@(argv[2])];
        NSDictionary *ext = info[@"NSExtension"];
        assert([ext[@"NSExtensionPointIdentifier"] isEqual:@"com.apple.quicklook.preview"]);
        NSDictionary *attrs = ext[@"NSExtensionAttributes"];
        assert([attrs[@"QLIsDataBasedPreview"] boolValue]);
        NSArray *types = attrs[@"QLSupportedContentTypes"];
        assert([types containsObject:@"public.plain-text"] && [types containsObject:@"public.source-code"]);
        assert(![types containsObject:@"public.data"] && ![types containsObject:@"public.item"]);
        Class providerClass = NSClassFromString(ext[@"NSExtensionPrincipalClass"]);
        assert([providerClass isSubclassOfClass:QLPreviewProvider.class]);
        id<QLPreviewingController> provider = [providerClass new];
        TestRequest *request = [TestRequest new];
        request.fileURL = url;
        __block int replies = 0;
        [provider providePreviewForFileRequest:(QLFilePreviewRequest *)request
                             completionHandler:^(QLPreviewReply *reply, NSError *error) {
            assert(reply && !error && reply.stringEncoding == NSUTF8StringEncoding);
            replies++;
        }];
        assert(replies == 1);

        rejected(url);
        rejected(folder);
        NSURL *link = [folder URLByAppendingPathComponent:@"link"];
        assert(symlink(url.fileSystemRepresentation, link.fileSystemRepresentation) == 0);
        NSURL *pipe = [folder URLByAppendingPathComponent:@"pipe"];
        assert(mkfifo(pipe.fileSystemRepresentation, 0600) == 0);
        rejected(pipe);
        assert([[NSData dataWithBytes:"A\0B" length:3] writeToURL:url atomically:NO]);
        rejected(url);
        assert([preview(url, [NSData data]) isEqual:@"(Empty file)"]);
        NSString *text = @"İstanbul, çığ 🦀\r\n<script>alert(1)</script>";
        assert([preview(url, utf8(text)) isEqual:text]);
        rejected(link);
        for (NSNumber *encoding in @[@(NSUTF8StringEncoding), @(NSUTF16LittleEndianStringEncoding),
             @(NSUTF16BigEndianStringEncoding), @(NSUTF32LittleEndianStringEncoding),
             @(NSUTF32BigEndianStringEncoding)]) {
            NSData *bytes = [[@"\uFEFF" stringByAppendingString:text] dataUsingEncoding:encoding.unsignedIntegerValue];
            assert([preview(url, bytes) isEqual:text]);
        }
        assert([preview(url, [NSData dataWithBytes:"caf\xe9" length:4]) isEqual:@"café"]);
        NSString *full = [@"" stringByPaddingToLength:NRRPreviewLimit withString:@"x" startingAtIndex:0];
        assert([preview(url, utf8(full)) isEqual:full]);
        NSString *bomHead = [full substringToIndex:NRRPreviewLimit - 3];
        NSString *bomText = [NSString stringWithFormat:@"\uFEFF%@more", bomHead];
        assert([preview(url, utf8(bomText)) hasPrefix:[bomHead stringByAppendingString:@"\n\n… Preview truncated."]]);
        for (NSUInteger i = 1; i <= 3; i++) {
            NSString *head = [full substringToIndex:NRRPreviewLimit - i];
            NSString *clipped = preview(url, utf8([head stringByAppendingString:@"🦀more"]));
            assert([clipped hasPrefix:[head stringByAppendingString:@"\n\n… Preview truncated."]]);
        }
        for (NSNumber *encoding in @[@(NSUTF16LittleEndianStringEncoding), @(NSUTF16BigEndianStringEncoding)]) {
            NSString *head = [full substringToIndex:NRRPreviewLimit / 2 - 2];
            NSString *source = [NSString stringWithFormat:@"\uFEFF%@🦀more", head];
            NSString *clipped = preview(url, [source dataUsingEncoding:encoding.unsignedIntegerValue]);
            assert([clipped hasPrefix:[head stringByAppendingString:@"\n\n… Preview truncated."]]);
        }
        assert([utf8([full substringToIndex:4096]) writeToURL:url atomically:NO]);
        measure(url, "4 KiB");
        assert([utf8([full stringByAppendingString:@"x"]) writeToURL:url atomically:NO]);
        assert(truncate(url.fileSystemRepresentation, 1LL << 30) == 0);
        measure(url, "1 GiB sparse");
        puts("Quick Look provider, text formats, boundaries and file checks passed.");
    }
}
