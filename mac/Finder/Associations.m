#import "WelcomePanel.h"
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

// Resolve only the requested type. A dynamic type is specific to its extension.
// Falling back to public.plain-text for an unknown suffix would also change .txt.
static UTType *fileType(NSString *ext) {
    UTType *type = [UTType typeWithFilenameExtension:ext];
    if ([ext isEqual:@"txt"] && (!type || type.dynamic)) return UTTypePlainText;
    if (!type || [type isEqual:UTTypeData] || [type isEqual:UTTypeItem] ||
        [type isEqual:UTTypeContent] || [type isEqual:UTTypeText] ||
        [type isEqual:UTTypeSourceCode] || [type conformsToType:UTTypeDirectory] ||
        [type conformsToType:UTTypeApplication] || [type conformsToType:UTTypeExecutable] ||
        [type conformsToType:UTTypeMovie] || [type conformsToType:UTTypeArchive]) {
        // For example, .ts can mean a transport stream or TypeScript.
        return [UTType typesWithTag:ext tagClass:UTTagClassFilenameExtension
                  conformingToType:UTTypeText].firstObject;
    }
    return type;
}

static NSArray<NSString *> *filteredExtensions(NSDictionary<NSString *, NSString *> *languages,
                                                NSString *search) {
    NSString *query = [search stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
    if ([query hasPrefix:@"."]) query = [query substringFromIndex:1];
    NSMutableArray *results = [NSMutableArray array];
    for (NSString *ext in languages) {
        if (!query.length || [ext localizedCaseInsensitiveContainsString:query] ||
            [languages[ext] localizedCaseInsensitiveContainsString:query]) [results addObject:ext];
    }
    [results sortUsingSelector:@selector(compare:)];
    NSString *first = query.length ? query.lowercaseString : @"txt";
    if ([results containsObject:first]) {
        [results removeObject:first];
        [results insertObject:first atIndex:0];
    }
    return results;
}

static NSString *affectedExtensions(NSString *ext, NSArray<NSString *> *tags) {
    NSMutableArray *names = [NSMutableArray arrayWithObject:[@"." stringByAppendingString:ext]];
    for (NSString *tag in tags) {
        NSString *name = [@"." stringByAppendingString:tag.lowercaseString];
        if (tag.length && ![names containsObject:name]) [names addObject:name];
    }
    return [names componentsJoinedByString:@", "];
}

static BOOL isCurrentApp(NSURL *url) {
    return url && [url.URLByResolvingSymlinksInPath isEqual:NSBundle.mainBundle.bundleURL.URLByResolvingSymlinksInPath];
}

@interface NRRAssociations : NSPanel <NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate>
@property NSDictionary<NSString *, NSString *> *languages;
@property NSArray<NSString *> *visibleExtensions;
@property NSSearchField *search;
@property NSTableView *table;
@property NSTextField *status;
@property NSButton *done;
@property BOOL pending;
@property BOOL canSetDefaults;
@end

@implementation NRRAssociations

- (instancetype)initWithLanguages:(NSDictionary *)languages {
    self = [super initWithContentRect:NSMakeRect(0, 0, 650, 442)
        styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    if (!self) return nil;
    self.title = @"File Associations";
    self.hidesOnDeactivate = NO;
    self.releasedWhenClosed = NO;
    self.canSetDefaults = canConfigureCurrentMacApp();
    self.languages = languages;
    self.search = [[NSSearchField alloc] initWithFrame:NSMakeRect(18, 395, 614, 28)];
    self.search.placeholderString = @"Search by extension or language";
    self.search.delegate = self;
    [self.contentView addSubview:self.search];
    self.initialFirstResponder = self.search;

    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(18, 59, 614, 324)];
    scroll.borderType = NSBezelBorder;
    scroll.hasVerticalScroller = YES;
    self.table = [[NSTableView alloc] initWithFrame:scroll.contentView.bounds];
    self.table.style = NSTableViewStylePlain;
    self.table.rowHeight = 30;
    self.table.usesAlternatingRowBackgroundColors = YES;
    self.table.columnAutoresizingStyle = NSTableViewUniformColumnAutoresizingStyle;
    self.table.allowsColumnReordering = NO;
    self.table.allowsColumnResizing = NO;
    NSArray *titles = @[@"Extension", @"Language", @"Default app", @""];
    CGFloat widths[] = {108, 146, 175, 149};
    for (NSUInteger i = 0; i < titles.count; ++i) {
        NSTableColumn *column = [[NSTableColumn alloc] initWithIdentifier:titles[i]];
        column.title = titles[i];
        column.width = widths[i];
        [self.table addTableColumn:column];
    }
    self.table.delegate = self;
    self.table.dataSource = self;
    scroll.documentView = self.table;
    [self.contentView addSubview:scroll];
    [self.table sizeToFit];

    self.status = [NSTextField labelWithString:@""];
    self.status.frame = NSMakeRect(20, 20, 505, 19);
    self.status.lineBreakMode = NSLineBreakByTruncatingTail;
    self.status.textColor = NSColor.secondaryLabelColor;
    [self.contentView addSubview:self.status];
    self.done = [NSButton buttonWithTitle:@"Done" target:self action:@selector(finish:)];
    self.done.frame = NSMakeRect(537, 12, 100, 32);
    self.done.keyEquivalent = @"\e";
    [self.contentView addSubview:self.done];
    [self filter];
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(refresh:)
        name:NSApplicationDidBecomeActiveNotification object:NSApp];
    return self;
}

- (NSWorkspace *)workspace { return NSWorkspace.sharedWorkspace; }

- (void)confirm:(NSAlert *)alert completion:(void (^)(NSModalResponse))completion {
    [alert beginSheetModalForWindow:self completionHandler:completion];
}

- (void)finish:(id)sender {
    if (!self.pending) [self.sheetParent endSheet:self];
}

- (void)refresh:(NSNotification *)note {
    if (!self.pending) [self.table reloadData];
}

- (void)filter {
    self.visibleExtensions = filteredExtensions(self.languages, self.search.stringValue);
    self.status.stringValue = self.visibleExtensions.count
        ? [NSString stringWithFormat:@"%lu of %lu extensions", (unsigned long)self.visibleExtensions.count,
           (unsigned long)self.languages.count] : @"No matching extensions";
    if (!self.canSetDefaults && self.visibleExtensions.count)
        self.status.stringValue = @"Open NotepadRR from Applications to change defaults.";
    [self.table reloadData];
    if (self.visibleExtensions.count) [self.table scrollRowToVisible:0];
}

- (void)controlTextDidChange:(NSNotification *)note { [self filter]; }

- (NSInteger)numberOfRowsInTableView:(NSTableView *)tableView {
    return self.visibleExtensions.count;
}

- (NSView *)tableView:(NSTableView *)table viewForTableColumn:(NSTableColumn *)column row:(NSInteger)row {
    NSString *ext = self.visibleExtensions[row];
    NSString *name = [@"." stringByAppendingString:ext];
    NSString *value;
    if ([column.identifier isEqual:@"Extension"]) value = name;
    else if ([column.identifier isEqual:@"Language"]) value = self.languages[ext];
    else {
        // Lookup stays lazy. Offscreen rows never trigger Launch Services queries.
        UTType *type = fileType(ext);
        NSURL *url = type ? [self.workspace URLForApplicationToOpenContentType:type] : nil;
        BOOL current = isCurrentApp(url);
        if (!column.identifier.length) {
            NSButton *button = [NSButton buttonWithTitle:current ? @"✓ Default" : (type ? @"Set as Default…" : @"Unavailable")
                target:self action:@selector(choose:)];
            button.identifier = ext;
            button.accessibilityLabel = [NSString stringWithFormat:@"%@ %@", name, button.title];
            button.controlSize = NSControlSizeSmall;
            button.enabled = self.canSetDefaults && type && !current && !self.pending;
            button.toolTip = type ? affectedExtensions(ext, type.tags[UTTagClassFilenameExtension])
                                  : @"macOS did not find a matching document type.";
            return button;
        }
        value = current ? @"NotepadRR" : url.lastPathComponent.stringByDeletingPathExtension ?: @"—";
    }
    NSTextField *label = [NSTextField labelWithString:value];
    label.lineBreakMode = NSLineBreakByTruncatingTail;
    label.toolTip = value;
    NSView *cell = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, column.width, table.rowHeight)];
    label.frame = NSMakeRect(0, (table.rowHeight - 17) / 2, column.width, 17);
    label.autoresizingMask = NSViewWidthSizable;
    [cell addSubview:label];
    return cell;
}

- (void)choose:(NSButton *)sender {
    NSString *ext = sender.identifier;
    if (!self.canSetDefaults || self.pending || self.attachedSheet || !self.languages[ext]) return;
    UTType *type = fileType(ext);
    if (!type || isCurrentApp([self.workspace URLForApplicationToOpenContentType:type])) {
        [self.table reloadData];
        return;
    }
    NSAlert *prompt = [NSAlert new];
    prompt.messageText = [NSString stringWithFormat:@"Open .%@ files with NotepadRR by default?", ext];
    prompt.informativeText = [NSString stringWithFormat:
        @"macOS changes the default for all files of this type (%@).\n\nAffected extensions include %@.",
        type.localizedDescription ?: type.identifier, affectedExtensions(ext, type.tags[UTTagClassFilenameExtension])];
    [prompt addButtonWithTitle:@"Set as Default"];
    [prompt addButtonWithTitle:@"Cancel"];
    [self confirm:prompt completion:^(NSModalResponse result) {
        if (result != NSAlertFirstButtonReturn) return;
        self.pending = YES;
        self.done.enabled = self.search.enabled = NO;
        self.status.stringValue = @"Waiting for macOS…";
        [self.table reloadData];
        [self.workspace setDefaultApplicationAtURL:NSBundle.mainBundle.bundleURL
            toOpenContentType:type completionHandler:^(NSError *error) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    self.pending = NO;
                    self.done.enabled = self.search.enabled = YES;
                    [self.table reloadData];
                    if (isCurrentApp([self.workspace URLForApplicationToOpenContentType:type])) {
                        self.status.stringValue = [NSString stringWithFormat:@"NotepadRR is the default for .%@ files.", ext];
                    } else {
                        self.status.stringValue = @"The default app did not change.";
                        if (error && error.code != NSUserCancelledError && self.sheetParent) {
                            NSAlert *failure = [NSAlert new];
                            failure.messageText = self.status.stringValue;
                            failure.informativeText = error.localizedDescription;
                            [failure beginSheetModalForWindow:self completionHandler:nil];
                        }
                    }
                });
            }];
    }];
}
@end

void nrr_manage_associations(const uint8_t *bytes, size_t size) {
    NSWindow *window = NSApp.keyWindow;
    if (!window || window.attachedSheet) return;
    NSData *data = [NSData dataWithBytes:bytes length:size];
    NSDictionary *languages = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if (![languages isKindOfClass:NSDictionary.class] || !languages.count) return;
    NRRAssociations *panel = [[NRRAssociations alloc] initWithLanguages:languages];
    [window beginSheet:panel completionHandler:nil];
}
