#import <QuickLookUI/QLFilePreviewRequest.h>
#import <QuickLookUI/QLPreviewProvider.h>
#import <QuickLookUI/QLPreviewReply.h>
#import <QuickLookUI/QLPreviewingController.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import "TextPreview.h"

@interface NRRTextPreviewProvider : QLPreviewProvider <QLPreviewingController>
@end

@implementation NRRTextPreviewProvider
- (void)providePreviewForFileRequest:(QLFilePreviewRequest *)request
                   completionHandler:(void (^)(QLPreviewReply *, NSError *))handler {
    NSURL *url = request.fileURL;
    QLPreviewReply *reply = [[QLPreviewReply alloc]
        initWithDataOfContentType:UTTypePlainText
        contentSize:CGSizeMake(860, 620)
        dataCreationBlock:^NSData *(QLPreviewReply *result, NSError **error) {
            result.stringEncoding = NSUTF8StringEncoding;
            return NRRPreviewData(url, error);
        }];
    handler(reply, nil);
}
@end
