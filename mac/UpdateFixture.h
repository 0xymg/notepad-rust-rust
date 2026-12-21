// Only compiled into disposable diagnostics builds. Never redirect a request
// or change trust settings. Serve a local response through NSURLSession.
static NSURL *NRRFixtureURL(void) {
    NSURL *root = NSBundle.mainBundle.bundleURL.URLByDeletingLastPathComponent;
    if (![root.lastPathComponent hasPrefix:@"test-gpui-"]) return nil;
    NSURL *file = [root URLByAppendingPathComponent:@"update-response.json"];
    return [NSFileManager.defaultManager fileExistsAtPath:file.path] ? file : nil;
}

@interface NRRUpdateFixture : NSURLProtocol
@end
@implementation NRRUpdateFixture
+ (BOOL)canInitWithRequest:(NSURLRequest *)request {
    return [request.URL.host isEqual:@"api.github.com"];
}
+ (NSURLRequest *)canonicalRequestForRequest:(NSURLRequest *)request { return request; }
- (void)startLoading {
    NSURL *file = NRRFixtureURL();
    NSData *body = file ? [NSData dataWithContentsOfURL:file] : nil;
    if (!body.length) {
        [self.client URLProtocol:self didFailWithError:
            [NSError errorWithDomain:NSURLErrorDomain code:NSURLErrorNotConnectedToInternet userInfo:nil]];
        return;
    }
    NSHTTPURLResponse *response = [[NSHTTPURLResponse alloc] initWithURL:self.request.URL
        statusCode:200 HTTPVersion:@"HTTP/1.1" headerFields:@{@"Content-Type": @"application/json"}];
    [self.client URLProtocol:self didReceiveResponse:response cacheStoragePolicy:NSURLCacheStorageNotAllowed];
    [self.client URLProtocol:self didLoadData:body];
    [self.client URLProtocolDidFinishLoading:self];
}
- (void)stopLoading {}
@end
