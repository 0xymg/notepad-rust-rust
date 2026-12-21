#import "WelcomePanel.h"

// The two integrations are independent. Never infer consent from dismissing
// the sheet, and let macOS report the result of each action.
@interface NRRWelcomeSurface : NSView
@end

@implementation NRRWelcomeSurface
- (BOOL)isFlipped { return YES; }

- (void)drawRect:(NSRect)dirtyRect {
    CGFloat width = self.bounds.size.width;
    [NSColor.windowBackgroundColor setFill];
    NSRectFill(dirtyRect);

    // A soft glow and a fading dot grid behind the application icon.
    NSColor *rust = [NSColor colorWithSRGBRed:1 green:0.39 blue:0.13 alpha:1];
    NSGradient *glow = [[NSGradient alloc] initWithStartingColor:[rust colorWithAlphaComponent:0.18]
                                                   endingColor:[rust colorWithAlphaComponent:0]];
    [glow drawFromCenter:NSMakePoint(width / 2, 28) radius:0
                toCenter:NSMakePoint(width / 2, 28) radius:126 options:0];
    for (CGFloat y = 9; y < 91; y += 14) {
        for (CGFloat x = width / 2 - 210; x <= width / 2 + 210; x += 14) {
            CGFloat fade = (1 - y / 98) * (1 - fabs(x - width / 2) / 224);
            [[NSColor.labelColor colorWithAlphaComponent:0.23 * fade] setFill];
            [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(x - 1, y - 1, 2, 2)] fill];
        }
    }

    NSRect card = NSMakeRect(24.5, 159.5, width - 49, 146);
    NSBezierPath *box = [NSBezierPath bezierPathWithRoundedRect:card xRadius:15 yRadius:15];
    [[NSColor.controlBackgroundColor colorWithAlphaComponent:0.66] setFill];
    [box fill];
    [NSColor.separatorColor setStroke];
    [box stroke];
    [NSBezierPath strokeLineFromPoint:NSMakePoint(41, 232.5) toPoint:NSMakePoint(width - 41, 232.5)];
    for (int i = 0; i < 2; i++) {
        NSColor *color = i ? NSColor.systemPurpleColor : NSColor.systemBlueColor;
        [[color colorWithAlphaComponent:0.12] setFill];
        [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(40, 178 + i * 73, 36, 36)
                                         xRadius:10 yRadius:10] fill];
    }
}
@end

@interface NRRWelcomePanel : NSPanel
@property BOOL installed;
@property BOOL pending;
@property BOOL openedSettings;
@property BOOL firstLaunch;
@property NSTextField *heading;
@property NSTextField *intro;
@property NSTextField *finderDetail;
@property NSTextField *editorDetail;
@property NSButton *finderAction;
@property NSButton *editorAction;
@property NSTextField *finderStatus;
@property NSTextField *editorStatus;
@property NSButton *finishAction;
@end

@implementation NRRWelcomePanel

- (NSTextField *)label:(NSString *)text frame:(NSRect)rect size:(CGFloat)size weight:(NSFontWeight)weight {
    NSTextField *label = [NSTextField wrappingLabelWithString:text];
    label.font = [NSFont systemFontOfSize:size weight:weight];
    label.textColor = weight == NSFontWeightRegular ? NSColor.secondaryLabelColor : NSColor.labelColor;
    label.frame = rect;
    [self.contentView addSubview:label];
    return label;
}

- (NSButton *)button:(NSString *)title action:(SEL)action frame:(NSRect)rect {
    NSButton *button = [NSButton buttonWithTitle:title target:self action:action];
    button.frame = rect;
    button.bezelStyle = NSBezelStyleRounded;
    button.font = [NSFont systemFontOfSize:12 weight:NSFontWeightMedium];
    [self.contentView addSubview:button];
    return button;
}

- (instancetype)initForParent:(NSWindow *)parent firstLaunch:(BOOL)first installed:(BOOL)installed {
    CGFloat width = MIN(506, MAX(428, parent.frame.size.width - 24));
    self = [super initWithContentRect:NSMakeRect(0, 0, width, 403)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskFullSizeContentView
        backing:NSBackingStoreBuffered defer:NO];
    if (!self) return nil;
    self.firstLaunch = first;
    self.installed = installed;
    self.titlebarAppearsTransparent = YES;
    self.titleVisibility = NSWindowTitleHidden;
    self.title = @"Set up NotepadRR";
    self.hidesOnDeactivate = NO;
    self.releasedWhenClosed = NO;
    self.contentView = [[NRRWelcomeSurface alloc] initWithFrame:NSMakeRect(0, 0, width, 403)];

    NSURL *artwork = [NSBundle.mainBundle URLForResource:@"NotepadRR-crab" withExtension:@"svg"];
    NSImage *crab = artwork ? [[NSImage alloc] initWithContentsOfURL:artwork] : nil;
    NSImageView *logo = [NSImageView imageViewWithImage:crab ?: NSApp.applicationIconImage];
    logo.frame = NSMakeRect(width / 2 - 40, 10, 80, 80);
    logo.imageScaling = NSImageScaleProportionallyUpOrDown;
    [self.contentView addSubview:logo];
    self.heading = [self label:@"" frame:NSMakeRect(12, 90, width - 24, 33) size:25 weight:NSFontWeightBold];
    self.heading.alignment = NSTextAlignmentCenter;
    self.intro = [self label:@"" frame:NSMakeRect(12, 125, width - 24, 23) size:13 weight:NSFontWeightRegular];
    self.intro.alignment = NSTextAlignmentCenter;

    for (int i = 0; i < 2; ++i) {
        CGFloat y = 160 + 73 * i;
        NSImage *symbol = [NSImage imageWithSystemSymbolName:i ? @"doc.text.fill" : @"folder.fill"
                                   accessibilityDescription:nil];
        NSImageView *icon = [NSImageView imageViewWithImage:symbol];
        icon.symbolConfiguration = [NSImageSymbolConfiguration configurationWithPointSize:18 weight:NSFontWeightMedium];
        icon.contentTintColor = i ? NSColor.systemPurpleColor : NSColor.systemBlueColor;
        icon.frame = NSMakeRect(46, y + 24, 24, 24);
        [self.contentView addSubview:icon];
        CGFloat textWidth = width - 239;
        [self label:i ? @"Default text editor" : @"Finder shortcuts"
              frame:NSMakeRect(88, y + 11, textWidth, 20) size:14 weight:NSFontWeightSemibold];
        NSTextField *detail = [self label:@"" frame:NSMakeRect(88, y + 32, textWidth, 35)
                                    size:12 weight:NSFontWeightRegular];
        NSButton *action = [self button:i ? @"Set as Default" : @"Open Settings…"
            action:i ? @selector(setDefault:) : @selector(openFinder:)
            frame:NSMakeRect(width - 149, y + 20, 116, 32)];
        NSTextField *status = [self label:@"" frame:NSMakeRect(width - 150, y + 28, 109, 20)
                                     size:12 weight:NSFontWeightSemibold];
        status.alignment = NSTextAlignmentRight;
        if (i) {
            self.editorDetail = detail;
            self.editorAction = action;
            self.editorStatus = status;
        } else {
            self.finderDetail = detail;
            self.finderAction = action;
            self.finderStatus = status;
        }
    }
    self.finishAction = [self button:@"Start Editing" action:@selector(finish:)
                              frame:NSMakeRect(21, 324, width - 42, 42)];
    self.finishAction.controlSize = NSControlSizeLarge;
    self.finishAction.font = [NSFont systemFontOfSize:14 weight:NSFontWeightSemibold];
    self.finishAction.keyEquivalent = @"\r";
    self.finishAction.bezelColor = [NSColor colorWithSRGBRed:0.8 green:0.27 blue:0.1 alpha:1];
    NSTextField *footnote = [self label:@"Manage these later in Preferences → File Association."
        frame:NSMakeRect(8, 371, width - 16, 20) size:11 weight:NSFontWeightRegular];
    footnote.alignment = NSTextAlignmentCenter;
    [self refresh];
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(activated:)
        name:NSApplicationDidBecomeActiveNotification object:NSApp];
    return self;
}

- (void)refresh {
    BOOL enabled = self.installed && nrr_finder_enabled();
    BOOL isDefault = nrr_is_default_text();
    self.heading.stringValue = self.firstLaunch ? @"Welcome to NotepadRR" :
        (!self.installed ? @"Finder extension missing" : (enabled ? @"Finder is ready" : @"Finder shortcuts are off"));
    self.intro.stringValue = self.firstLaunch ? @"Choose how you’d like to work with files on your Mac." :
        (enabled ? @"Right-click in Finder to create a new file." : @"Set up quick access to your files from Finder.");
    self.finderDetail.stringValue = !self.installed ? @"Reinstall NotepadRR from the full disk image." :
        (self.openedSettings && !enabled ? @"Turn on NotepadRR in the File Providers panel." :
         @"Right-click to create files or open them in NotepadRR.");
    self.finderAction.hidden = enabled || !self.installed;
    self.finderStatus.hidden = !self.finderAction.hidden;
    self.finderStatus.stringValue = self.installed ? @"✓  Enabled" : @"Missing";
    self.finderStatus.textColor = self.installed ? NSColor.systemGreenColor : NSColor.systemOrangeColor;
    self.editorDetail.toolTip = nil;
    self.editorDetail.stringValue = @"Double-click .txt files to open them in NotepadRR.";
    self.editorAction.hidden = isDefault;
    self.editorAction.enabled = !self.pending;
    self.editorAction.title = self.pending ? @"Setting…" : @"Set as Default";
    self.editorStatus.hidden = !isDefault;
    self.editorStatus.stringValue = @"✓  Default";
    self.editorStatus.textColor = NSColor.systemGreenColor;
    self.finishAction.title = self.firstLaunch ? @"Start Editing" : (enabled ? @"Done" : @"Not Now");
}

- (void)activated:(NSNotification *)note {
    [self refresh];
}

- (void)openFinder:(id)sender {
    self.openedSettings = YES;
    [self refresh];
    nrr_manage_finder();
}

- (void)setDefault:(id)sender {
    if (self.pending) return;
    self.pending = YES;
    [self refresh];
    __weak NRRWelcomePanel *panel = self;
    nrr_request_plain_text(^(BOOL changed, NSError *error) {
        NRRWelcomePanel *sheet = panel;
        if (!sheet) return;
        sheet.pending = NO;
        [sheet refresh];
        if (!changed) {
            sheet.editorDetail.stringValue = @"Default unchanged. Try again or use Finder → Get Info.";
            sheet.editorDetail.toolTip = error.localizedDescription;
        }
    });
}

- (void)finish:(id)sender {
    [NSUserDefaults.standardUserDefaults setBool:YES forKey:welcomeCompleted];
    [NSNotificationCenter.defaultCenter removeObserver:self];
    [self.sheetParent endSheet:self];
}

- (void)cancelOperation:(id)sender {
    [self finish:sender];
}
@end

void nrr_show_welcome(NSWindow *parent, BOOL firstLaunch, BOOL installed) {
    NRRWelcomePanel *sheet = [[NRRWelcomePanel alloc] initForParent:parent
        firstLaunch:firstLaunch installed:installed];
    [parent beginSheet:sheet completionHandler:nil];
}
