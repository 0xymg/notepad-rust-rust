#import <Foundation/Foundation.h>
#ifdef NRR_DIAGNOSTIC_UPDATES
#import "UpdateFixture.h"
#endif

// Called once per check. The completion owns the Rust context until it calls
// back, including timeout, transport failure and HTTP error paths.
static NSURLSessionConfiguration *updateConfiguration(const char *host, uint16_t port) {
    NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    if (host && port) {
        config.connectionProxyDictionary = @{
            @"HTTPSEnable": @YES, @"HTTPSProxy": [NSString stringWithUTF8String:host], @"HTTPSPort": @(port),
            @"HTTPEnable": @YES, @"HTTPProxy": [NSString stringWithUTF8String:host], @"HTTPPort": @(port)
        };
    }
    return config;
}

void nrr_latest_release(void *context, bool releaseCandidate, const char *proxy, uint16_t port,
                        void (*complete)(void *, NSInteger, const unsigned char *, size_t)) {
    @autoreleasepool {
        NSURL *url = [NSURL URLWithString:releaseCandidate
            ? @"https://api.github.com/repos/0xymg/notepadrr/releases?per_page=30"
            : @"https://api.github.com/repos/0xymg/notepadrr/releases/latest"];
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url
            cachePolicy:NSURLRequestReloadIgnoringLocalCacheData timeoutInterval:10];
        [request setValue:@"NotepadRR" forHTTPHeaderField:@"User-Agent"];
        [request setValue:@"application/vnd.github+json" forHTTPHeaderField:@"Accept"];

        NSURLSessionConfiguration *config = updateConfiguration(proxy, port);
        config.timeoutIntervalForResource = 15;
        config.HTTPCookieStorage = nil;
        config.URLCredentialStorage = nil;
        config.URLCache = nil;
#ifdef NRR_DIAGNOSTIC_UPDATES
        if (NRRFixtureURL()) config.protocolClasses = @[NRRUpdateFixture.class];
#endif
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config];
        NSURLSessionDataTask *task = [session dataTaskWithRequest:request
            completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
                if (error || ![response isKindOfClass:NSHTTPURLResponse.class] ||
                    ![response.URL isEqual:url]) {
                    complete(context, 0, NULL, 0);
                    return;
                }
                complete(context, ((NSHTTPURLResponse *)response).statusCode, data.bytes, data.length);
            }];
        [task resume];
        [session finishTasksAndInvalidate];
    }
}
