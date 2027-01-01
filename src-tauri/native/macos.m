#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <UserNotifications/UserNotifications.h>
#import <Vision/Vision.h>
#import <dlfcn.h>

void acrux_notification_permission(void) {
    if (!NSBundle.mainBundle.bundleIdentifier) return;
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
        if (settings.authorizationStatus == UNAuthorizationStatusNotDetermined) {
            [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert
                completionHandler:^(BOOL granted, NSError *error) {}];
        }
    }];
}

void acrux_update_notification(const char *text) {
    @autoreleasepool {
        if (!NSBundle.mainBundle.bundleIdentifier) return;
        NSString *body = [NSString stringWithUTF8String:text];
        UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
        [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
            if (settings.authorizationStatus != UNAuthorizationStatusAuthorized) return;
            UNMutableNotificationContent *content = [UNMutableNotificationContent new];
            content.title = @"Acrux Alpha";
            content.body = body;
            [center addNotificationRequest:[UNNotificationRequest requestWithIdentifier:@"acrux-update"
                content:content trigger:nil] withCompletionHandler:nil];
        }];
    }
}

// Keep selection tied to the Roblox bundle and its on-screen game window.
typedef struct { int32_t pid; uint32_t id; double x,y,w,h; } Target;
bool acrux_window(Target *out, bool front) {
    @autoreleasepool {
        NSArray<NSRunningApplication *> *players =
            [NSRunningApplication runningApplicationsWithBundleIdentifier:@"com.roblox.RobloxPlayer"];
        NSRunningApplication *app = nil;
        for (NSRunningApplication *player in players) {
            if (player.terminated) continue;
            if (player.active) { app = player; break; }
            if (!app && !front) app = player;
        }
        if (!app) return false;
        NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
        double best = 0;
        for (NSDictionary *info in windows) {
            if ([info[(id)kCGWindowOwnerPID] intValue] != app.processIdentifier || [info[(id)kCGWindowLayer] intValue]!=0) continue;
            CGRect r;
            if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)info[(id)kCGWindowBounds], &r)
                || r.size.width<160 || r.size.height<120 || r.size.width*r.size.height <= best) continue;
            *out=(Target){app.processIdentifier,[info[(id)kCGWindowNumber] unsignedIntValue],r.origin.x,r.origin.y,r.size.width,r.size.height};
            best = r.size.width*r.size.height;
        }
        return best > 0;
    }
}
bool acrux_focus(int32_t pid) {
    @autoreleasepool {
        return [[NSRunningApplication runningApplicationWithProcessIdentifier:pid] activateWithOptions:NSApplicationActivateIgnoringOtherApps];
    }
}
// Query exactly what the app uses. A screen preview does not post events.
// Only the user's action in the permissions dialog requests a system prompt.
uint32_t acrux_access(uint32_t request) {
    @autoreleasepool {
        if (request == 1 && !CGPreflightScreenCaptureAccess()) CGRequestScreenCaptureAccess();
        if (request == 2 && !CGPreflightPostEventAccess()) CGRequestPostEventAccess();
        if (request == 4 && !CGPreflightListenEventAccess()) CGRequestListenEventAccess();
        return (CGPreflightScreenCaptureAccess() ? 1u : 0u)
             | (CGPreflightPostEventAccess() ? 2u : 0u)
             | (CGPreflightListenEventAccess() ? 4u : 0u);
    }
}
bool acrux_snapshot(Target target, uint8_t *rgba, size_t w,size_t h) {
    @autoreleasepool {
        CGImageRef image=NULL;
        if (@available(macOS 14.0,*)) {
            static SCContentFilter *filter=nil;
            static uint32_t last = 0;
            static int32_t owner = 0;
            if (!filter || last != target.id || owner != target.pid) {
                dispatch_semaphore_t done=dispatch_semaphore_create(0);
                __block SCWindow *found=nil;
                [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES completionHandler:^(SCShareableContent *content,NSError *error){
                    for(SCWindow *candidate in content.windows) if(candidate.windowID==target.id && candidate.owningApplication.processID==target.pid) {found=candidate;break;}
                    dispatch_semaphore_signal(done);
                }];
                if(dispatch_semaphore_wait(done,dispatch_time(DISPATCH_TIME_NOW,2*NSEC_PER_SEC)) || !found)return false;
                filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:found];
                if (!filter) return false;
                last = target.id;
                owner = target.pid;
            }
            SCStreamConfiguration *config=[SCStreamConfiguration new];
            config.width=w;config.height=h;config.showsCursor=NO;config.ignoreShadowsSingleWindow=YES;
            dispatch_semaphore_t done=dispatch_semaphore_create(0);
            // ARC manages the image even when a late completion arrives after timeout.
            __block id result=nil;
            [SCScreenshotManager captureImageWithFilter:filter configuration:config completionHandler:^(CGImageRef captured,NSError *error){
                if(captured) result=(__bridge id)captured;
                dispatch_semaphore_signal(done);
            }];
            if(dispatch_semaphore_wait(done,dispatch_time(DISPATCH_TIME_NOW,2*NSEC_PER_SEC)) || !result) {filter=nil;return false;}
            image=CGImageRetain((__bridge CGImageRef)result);
        } else {
            typedef CGImageRef (*Legacy)(CGRect,CGWindowListOption,CGWindowID,CGWindowImageOption);
            Legacy capture=(Legacy)dlsym(RTLD_DEFAULT,"CGWindowListCreateImage");
            if(capture)image=capture(CGRectNull,kCGWindowListOptionIncludingWindow,target.id,kCGWindowImageBoundsIgnoreFraming);
        }
        if(!image)return false;
        CGColorSpaceRef cs=CGColorSpaceCreateDeviceRGB();
        CGContextRef ctx=CGBitmapContextCreate(rgba,w,h,8,w*4,cs,kCGImageAlphaPremultipliedLast|kCGBitmapByteOrder32Big);
        CGColorSpaceRelease(cs);
        if(ctx){CGContextDrawImage(ctx,CGRectMake(0,0,w,h),image);CGContextRelease(ctx);}
        CGImageRelease(image);return ctx!=NULL;
    }
}
void acrux_cursor(double *x,double *y){
    CGEventRef e=CGEventCreate(NULL); if(!e){*x=NAN;*y=NAN;return;}CGPoint p=CGEventGetLocation(e);*x=p.x;*y=p.y;CFRelease(e);
}
bool acrux_pressed(uint16_t key){return CGEventSourceKeyState(kCGEventSourceStateCombinedSessionState,key);}
// Read only the movement controls while the game is in front. Do not
// install a system-wide event tap or retain keyboard events.
bool acrux_route_pressed(uint16_t key) {
    return CGEventSourceKeyState(kCGEventSourceStateHIDSystemState, key) || acrux_pressed(key);
}
bool acrux_left(void){return CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState,kCGMouseButtonLeft);}
// A zero window ID keeps the foreground path. Never move the user's pointer
// for a window-bound action or post it to the global event stream.
static bool canPost(int32_t pid, uint32_t windowID, bool release) {
    NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
    if (!app || app.terminated || ![app.bundleIdentifier isEqualToString:@"com.roblox.RobloxPlayer"]) return false;
    if (windowID == 0) return release || (app.active && CGPreflightPostEventAccess());
    if (!CGPreflightPostEventAccess()) return false;
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionIncludingWindow, windowID));
    for (NSDictionary *info in windows) {
        if ([info[(id)kCGWindowOwnerPID] intValue] == pid &&
            [info[(id)kCGWindowNumber] unsignedIntValue] == windowID &&
            (release || [info[(id)kCGWindowIsOnscreen] boolValue])) return true;
    }
    return false;
}

// Keep key-up possible even if Roblox loses focus while a key is down.
bool acrux_key(int32_t pid, uint32_t windowID, uint16_t key, bool down) {
    @autoreleasepool {
        if (!canPost(pid, windowID, !down)) return false;
        CGEventRef event = CGEventCreateKeyboardEvent(NULL, key, down);
        if (!event) return false;
        if (windowID) CGEventSetFlags(event, 0);
        CGEventPostToPid(pid, event);
        CFRelease(event);
        return true;
    }
}
bool acrux_mouse(int32_t pid,uint32_t windowID,int kind,double x,double y,int32_t deltaY){
    @autoreleasepool {
        const CGEventType types[]={kCGEventLeftMouseDown,kCGEventLeftMouseUp,kCGEventRightMouseDown,kCGEventRightMouseUp,kCGEventRightMouseDragged,kCGEventMouseMoved};
        if (kind < 0 || kind >= 6) return false;
        bool release = kind == 1 || kind == 3;
        if (!canPost(pid, windowID, release)) return false;
        // Roblox hit-tests the actual cursor. A process-local down/up pair alone
        // leaves that cursor on the previous button.
        CGPoint point = CGPointMake(x,y);
        if (!windowID && kind == 5 && CGWarpMouseCursorPosition(point) != kCGErrorSuccess) return false;
        CGEventRef e = CGEventCreateMouseEvent(NULL, types[kind], point,
            (kind >= 2 && kind <= 4) ? kCGMouseButtonRight : kCGMouseButtonLeft);
        if (!e) return false;
        if (windowID) {
            CGEventSetFlags(e, 0);
            CGEventSetIntegerValueField(e, kCGMouseEventWindowUnderMousePointer, windowID);
            CGEventSetIntegerValueField(e, kCGMouseEventWindowUnderMousePointerThatCanHandleThisEvent, windowID);
        }
        if (kind < 4) CGEventSetIntegerValueField(e,kCGMouseEventClickState,1);
        if (kind == 4) CGEventSetIntegerValueField(e,kCGMouseEventDeltaY,deltaY);
        CGEventPostToPid(pid,e);
        CFRelease(e);
        return true;
    }
}
// Process-targeted modifier events are not the global keyboard state.
// Set Cmd explicitly on both A events so search fields select existing text.
bool acrux_select_all(int32_t pid, uint32_t windowID) {
    @autoreleasepool {
        if (!canPost(pid, windowID, false)) return false;
        CGEventRef event = CGEventCreateKeyboardEvent(NULL, 0, true);
        if (!event) return false;
        CGEventSetFlags(event, kCGEventFlagMaskCommand);
        CGEventPostToPid(pid, event);
        CGEventSetType(event, kCGEventKeyUp);
        CGEventPostToPid(pid, event);
        CFRelease(event);
        return true;
    }
}
bool acrux_text(int32_t pid, uint32_t windowID, const uint16_t *text, size_t n) {
    @autoreleasepool {
        if (!canPost(pid, windowID, false) || n == 0 || n > 2) return false;
        CGEventRef event = CGEventCreateKeyboardEvent(NULL, 0, true);
        if (!event) return false;
        CGEventSetFlags(event, 0);
        CGEventKeyboardSetUnicodeString(event, n, text);
        CGEventPostToPid(pid, event);
        CGEventSetType(event, kCGEventKeyUp);
        CGEventPostToPid(pid, event);
        CFRelease(event);
        return true;
    }
}
char *acrux_read_text(const uint8_t *rgba,size_t w,size_t h){
    @autoreleasepool{
        CGColorSpaceRef cs=CGColorSpaceCreateDeviceRGB();
        CGContextRef ctx=CGBitmapContextCreate((void*)rgba,w,h,8,w*4,cs,kCGImageAlphaPremultipliedLast|kCGBitmapByteOrder32Big);
        CGColorSpaceRelease(cs);if(!ctx)return NULL;
        CGImageRef img=CGBitmapContextCreateImage(ctx);CGContextRelease(ctx);if(!img)return NULL;
        VNRecognizeTextRequest *req=[VNRecognizeTextRequest new];req.recognitionLevel=VNRequestTextRecognitionLevelAccurate;
        req.recognitionLanguages=@[@"en-US"];req.usesLanguageCorrection=NO;
        VNImageRequestHandler *handler=[[VNImageRequestHandler alloc] initWithCGImage:img options:@{}];
        BOOL ok=[handler performRequests:@[req] error:nil];CGImageRelease(img);if(!ok)return NULL;
        NSMutableArray *lines=[NSMutableArray array];
        for(VNRecognizedTextObservation *obs in req.results){
            NSString *text=[obs topCandidates:1].firstObject.string;CGRect r=obs.boundingBox;
            if(text)[lines addObject:@[text,@(r.origin.x*w),@((1-CGRectGetMaxY(r))*h),@(r.size.width*w),@(r.size.height*h)]];
        }
        NSData *json=[NSJSONSerialization dataWithJSONObject:lines options:0 error:nil];
        NSString *str=[[NSString alloc]initWithData:json encoding:NSUTF8StringEncoding];
        return str?strdup(str.UTF8String):NULL;
    }
}
void acrux_free(char *s){free(s);}
