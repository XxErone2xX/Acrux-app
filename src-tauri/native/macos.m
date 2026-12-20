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
        NSRunningApplication *app = [NSRunningApplication runningApplicationsWithBundleIdentifier:@"com.roblox.RobloxPlayer"].firstObject;
        if (!app || (front && !app.active)) return false;
        NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly|kCGWindowListExcludeDesktopElements,kCGNullWindowID));
        for (NSDictionary *info in windows) {
            if ([info[(id)kCGWindowOwnerPID] intValue] != app.processIdentifier || [info[(id)kCGWindowLayer] intValue]!=0) continue;
            CGRect r;
            if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)info[(id)kCGWindowBounds], &r) || r.size.width<160 || r.size.height<120) continue;
            *out=(Target){app.processIdentifier,[info[(id)kCGWindowNumber] unsignedIntValue],r.origin.x,r.origin.y,r.size.width,r.size.height};
            return true;
        }
        return false;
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
        return (CGPreflightScreenCaptureAccess() ? 1u : 0u)
             | (CGPreflightPostEventAccess() ? 2u : 0u);
    }
}
bool acrux_snapshot(Target target, uint8_t *rgba, size_t w,size_t h) {
    @autoreleasepool {
        CGImageRef image=NULL;
        if (@available(macOS 14.0,*)) {
            static SCContentFilter *filter=nil;
            static uint32_t last=0;
            if (!filter || last!=target.id) {
                dispatch_semaphore_t done=dispatch_semaphore_create(0);
                __block SCWindow *found=nil;
                [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES completionHandler:^(SCShareableContent *content,NSError *error){
                    for(SCWindow *candidate in content.windows) if(candidate.windowID==target.id && candidate.owningApplication.processID==target.pid) {found=candidate;break;}
                    dispatch_semaphore_signal(done);
                }];
                if(dispatch_semaphore_wait(done,dispatch_time(DISPATCH_TIME_NOW,2*NSEC_PER_SEC)) || !found)return false;
                filter=[[SCContentFilter alloc] initWithDesktopIndependentWindow:found]; last=target.id;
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
bool acrux_left(void){return CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState,kCGMouseButtonLeft);}
void acrux_key(int32_t pid,uint16_t key,bool down){
    if (down && (!CGPreflightPostEventAccess() || ![NSRunningApplication runningApplicationWithProcessIdentifier:pid].active)) return;
    CGEventRef e=CGEventCreateKeyboardEvent(NULL,key,down); if(e){CGEventPostToPid(pid,e);CFRelease(e);}
}
bool acrux_mouse(int32_t pid,int kind,double x,double y,int32_t deltaY){
    @autoreleasepool {
        const CGEventType types[]={kCGEventLeftMouseDown,kCGEventLeftMouseUp,kCGEventRightMouseDown,kCGEventRightMouseUp,kCGEventRightMouseDragged,kCGEventMouseMoved};
        if (kind < 0 || kind >= 6) return false;
        bool release = kind == 1 || kind == 3;
        bool active = [NSRunningApplication runningApplicationWithProcessIdentifier:pid].active;
        if (!release && (!active || !CGPreflightPostEventAccess())) return false;
        // Roblox hit-tests the actual cursor. A process-local down/up pair alone
        // leaves that cursor on the previous button.
        CGPoint point = CGPointMake(x,y);
        if (kind == 5 && CGWarpMouseCursorPosition(point) != kCGErrorSuccess) return false;
        CGEventRef e = CGEventCreateMouseEvent(NULL, types[kind], point,
            (kind >= 2 && kind <= 4) ? kCGMouseButtonRight : kCGMouseButtonLeft);
        if (!e) return false;
        if (kind < 4) CGEventSetIntegerValueField(e,kCGMouseEventClickState,1);
        if (kind == 4) CGEventSetIntegerValueField(e,kCGMouseEventDeltaY,deltaY);
        CGEventPostToPid(pid,e);
        CFRelease(e);
        return true;
    }
}
void acrux_text(int32_t pid,const uint16_t *text,size_t n){
    if (!CGPreflightPostEventAccess() || ![NSRunningApplication runningApplicationWithProcessIdentifier:pid].active) return;
    CGEventRef e=CGEventCreateKeyboardEvent(NULL,0,true);
    if(e){CGEventKeyboardSetUnicodeString(e,n,text);CGEventPostToPid(pid,e);CGEventSetType(e,kCGEventKeyUp);CGEventPostToPid(pid,e);CFRelease(e);}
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
