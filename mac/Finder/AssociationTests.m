#import "Associations.m"
#import <assert.h>

// Test the real sheet without making any writes to Launch Services.
@interface TestWorkspace : NSObject
@property NSMutableDictionary *handlers;
@property NSUInteger writes;
@property BOOL decline;
@end
@implementation TestWorkspace
- (NSURL *)URLForApplicationToOpenContentType:(UTType *)type {
    return self.handlers[type.identifier];
}
- (void)setDefaultApplicationAtURL:(NSURL *)app toOpenContentType:(UTType *)type
                completionHandler:(void (^)(NSError *))completion {
    self.writes++;
    if (!self.decline) self.handlers[type.identifier] = app;
    completion(nil);
}
@end

@interface TestPanel : NRRAssociations
@property TestWorkspace *mock;
@property BOOL confirmChange;
@end
@implementation TestPanel
- (NSWorkspace *)workspace { return (NSWorkspace *)self.mock; }
- (void)confirm:(NSAlert *)alert completion:(void (^)(NSModalResponse))completion {
    assert([alert.informativeText containsString:@".csv"]);
    completion(self.confirmChange ? NSAlertFirstButtonReturn : NSAlertSecondButtonReturn);
}
@end

static void waitForResult(TestPanel *panel) {
    NSDate *timeout = [NSDate dateWithTimeIntervalSinceNow:2];
    while (panel.pending && timeout.timeIntervalSinceNow > 0) {
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.01]];
    }
    assert(!panel.pending && panel.done.enabled && panel.search.enabled);
}

int main(int argc, char **argv) {
    @autoreleasepool {
        assert(argc == 2);
        [NSApplication sharedApplication];
        NSData *data = [NSData dataWithContentsOfFile:@(argv[1])];
        NSDictionary *languages = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
        assert(languages.count > 300);
        NSArray *all = filteredExtensions(languages, @"");
        assert(all.count == languages.count && [all.firstObject isEqual:@"txt"]);
        assert([filteredExtensions(languages, @" .JSON ").firstObject isEqual:@"json"]);
        assert([filteredExtensions(languages, @"C++") containsObject:@"hpp"]);
        assert([filteredExtensions(languages, @"rust") containsObject:@"rs"]);
        assert(!filteredExtensions(languages, @"...no-match").count);
        NSString *aliases = affectedExtensions(@"md", @[@"md", @"markdown", @"MD"]);
        assert([aliases isEqual:@".md, .markdown"]);
        assert(![fileType(@"csv") isEqual:fileType(@"txt")]);

        TestPanel *panel = [[TestPanel alloc] initWithLanguages:languages];
        panel.mock = [TestWorkspace new];
        panel.mock.handlers = [NSMutableDictionary dictionary];
        [panel.contentView layoutSubtreeIfNeeded];
        assert(panel.table.numberOfRows == (NSInteger)languages.count);
        panel.search.stringValue = @".CSV";
        [panel filter];
        assert([panel.visibleExtensions.firstObject isEqual:@"csv"]);
        NSButton *button = [panel.table viewAtColumn:3 row:0 makeIfNecessary:YES];
        assert([button.identifier isEqual:@"csv"] && button.enabled);
        [panel choose:button];
        assert(!panel.pending && !panel.mock.writes);
        panel.confirmChange = YES;
        panel.canSetDefaults = NO;
        [panel filter];
        NSButton *blocked = [panel.table viewAtColumn:3 row:0 makeIfNecessary:YES];
        assert(!blocked.enabled && [panel.status.stringValue containsString:@"Applications"]);
        [panel choose:blocked];
        assert(!panel.pending && !panel.mock.writes);
        panel.canSetDefaults = YES;
        [panel filter];
        button = [panel.table viewAtColumn:3 row:0 makeIfNecessary:YES];
        panel.mock.decline = YES;
        [panel choose:button];
        assert(panel.pending && !panel.done.enabled);
        [panel choose:button];
        waitForResult(panel);
        assert(panel.mock.writes == 1 && !panel.mock.handlers.count);
        assert([panel.status.stringValue containsString:@"did not change"]);
        panel.mock.decline = NO;
        [panel choose:button];
        waitForResult(panel);
        assert(panel.mock.writes == 2 && panel.mock.handlers.count == 1);
        assert(isCurrentApp(panel.mock.handlers[fileType(@"csv").identifier]));
        NSButton *current = [panel.table viewAtColumn:3 row:0 makeIfNecessary:YES];
        assert(!current.enabled && [current.title containsString:@"Default"]);
        assert(!panel.mock.handlers[fileType(@"txt").identifier]);
        NSLog(@"%lu extensions, search, shared types, cancel, decline and single-type changes passed",
              (unsigned long)all.count);
    }
}
