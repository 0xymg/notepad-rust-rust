#import <Foundation/Foundation.h>

enum { NRRPreviewLimit = 128 * 1024 };
NSData *NRRPreviewData(NSURL *url, NSError **error);
