#import <AppKit/AppKit.h>
#import <IOKit/pwr_mgt/IOPMLib.h>
#import <UserNotifications/UserNotifications.h>
static IOPMAssertionID assertion;
bool tamp_power(bool enabled) {
    if (enabled && !assertion)
        return IOPMAssertionCreateWithName(kIOPMAssertionTypePreventUserIdleSystemSleep,
            kIOPMAssertionLevelOn, CFSTR("Tamp is encoding video"), &assertion) == kIOReturnSuccess;
    if (!enabled && assertion) {
        if (IOPMAssertionRelease(assertion) != kIOReturnSuccess) return false;
        assertion = 0;
    }
    return true;
}
void tamp_observe(void (*wake)(void)) {
    [NSWorkspace.sharedWorkspace.notificationCenter addObserverForName:NSWorkspaceDidWakeNotification
        object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *n){wake();}];
}
void tamp_notify(const char *text) {
    @autoreleasepool {
        if (!NSBundle.mainBundle.bundleIdentifier) return;
        NSString *body = @(text);
        UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
        [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert completionHandler:^(BOOL ok,NSError *err){
            if(!ok) return;
            UNMutableNotificationContent *content = [UNMutableNotificationContent new];
            content.title = @"Tamp — Queue finished";
            content.body = body;
            [center addNotificationRequest:[UNNotificationRequest requestWithIdentifier:NSUUID.UUID.UUIDString content:content trigger:nil] withCompletionHandler:nil];
        }];
    }
}
bool tamp_confirm(void) {
    NSAlert *alert = [NSAlert new];
    alert.messageText = @"Quit Tamp?";
    alert.informativeText = @"Active encodes will restart from the beginning next time you start the queue.";
    [alert addButtonWithTitle:@"Keep Encoding"];
    [alert addButtonWithTitle:@"Stop and Quit"];
    return alert.runModal == NSAlertSecondButtonReturn;
}
void tamp_reveal(const char *path) {
    [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[[NSURL fileURLWithPath:@(path)]]];
}
void tamp_copy(const char *text) {
    [NSPasteboard.generalPasteboard clearContents];
    [NSPasteboard.generalPasteboard setString:@(text) forType:NSPasteboardTypeString];
}
void tamp_pick(void (*callback)(const char *)) {
    NSOpenPanel *p = NSOpenPanel.openPanel;
    p.canChooseDirectories = YES;
    p.canChooseFiles = YES;
    p.allowsMultipleSelection = YES;
    if (p.runModal == NSModalResponseOK) {
        NSData *json = [NSJSONSerialization dataWithJSONObject:[p.URLs valueForKey:@"path"] options:0 error:nil];
        callback([[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding].UTF8String);
    }
}
