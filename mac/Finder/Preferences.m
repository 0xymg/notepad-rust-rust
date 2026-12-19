#import <AppKit/AppKit.h>
#import <FinderSync/FinderSync.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

// Called from the settings page on the AppKit main thread.
int nrr_finder_enabled(void) {
    return FIFinderSyncController.isExtensionEnabled ? 1 : 0;
}

void nrr_manage_finder(void) {
    [FIFinderSyncController showExtensionManagementInterface];
}

void nrr_default_text(void) {
    NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
    NSURL *app = NSBundle.mainBundle.bundleURL;
    NSString *name = [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleDisplayName"] ?: @"NotepadRR";
    UTType *type = [UTType typeWithFilenameExtension:@"txt"];
    if (!type || type.isDynamic) type = UTTypePlainText;
    NSWindow *window = NSApp.keyWindow;
    if (!window || window.attachedSheet || !type) return;

    NSAlert *prompt = [NSAlert new];
    if ([[workspace URLForApplicationToOpenContentType:type] isEqual:app]) {
        prompt.messageText = [NSString stringWithFormat:@"%@ is already the default for plain text.", name];
        [prompt beginSheetModalForWindow:window completionHandler:nil];
        return;
    }
    prompt.messageText = [NSString stringWithFormat:@"Open plain text files with %@ by default?", name];
    prompt.informativeText = @"This applies to .txt and other files of the same macOS type. You can change it later in Finder → Get Info → Open with.";
    [prompt addButtonWithTitle:@"Set as Default"];
    [prompt addButtonWithTitle:@"Cancel"];
    [prompt beginSheetModalForWindow:window completionHandler:^(NSModalResponse result) {
        if (result != NSAlertFirstButtonReturn) return;
        [workspace setDefaultApplicationAtURL:app toOpenContentType:type completionHandler:^(NSError *error) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (!window.isVisible) return;
                NSAlert *status = [NSAlert new];
                BOOL changed = [[NSWorkspace.sharedWorkspace URLForApplicationToOpenContentType:type] isEqual:app];
                status.messageText = changed ? [NSString stringWithFormat:@"%@ is now the default for plain text.", name] : @"The default app did not change.";
                if (!changed) status.informativeText = error.localizedDescription ?: @"Try Get Info → Open with → Change All on a .txt file.";
                [status beginSheetModalForWindow:window completionHandler:nil];
            });
        }];
    }];
}
