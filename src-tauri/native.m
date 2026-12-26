#import <AppKit/AppKit.h>
#import <IOKit/IOKitLib.h>
#import <Metal/Metal.h>
#include <string.h>

double ew_gpu(void) {
    @autoreleasepool {
        io_iterator_t devices=0;
        if(IOServiceGetMatchingServices(kIOMainPortDefault,IOServiceMatching("IOAccelerator"),&devices)!=KERN_SUCCESS)return -1;
        double load=-1;
        io_object_t device;
        while((device=IOIteratorNext(devices))){
            NSDictionary *stats=CFBridgingRelease(IORegistryEntryCreateCFProperty(device,CFSTR("PerformanceStatistics"),kCFAllocatorDefault,0));
            NSNumber *util=stats[@"Device Utilization %"];
            if([util isKindOfClass:NSNumber.class])load=MAX(load,util.doubleValue);
            IOObjectRelease(device);
        }
        IOObjectRelease(devices);
        return load;
    }
}

// Execute fixed, app-owned scripts only; no script is supplied by a widget.
char *ew_spotify(int action) {
    @autoreleasepool {
        if(![NSRunningApplication runningApplicationsWithBundleIdentifier:@"com.spotify.client"].count)return strdup("{\"playing\":false,\"status\":\"Open Spotify to connect\"}");
        NSArray *commands=@[@"",@"playpause",@"next track",@"previous track",@"set shuffling to (not shuffling)",@"set repeating to (not repeating)"];
        if(action<0||(NSUInteger)action>=commands.count)return NULL;
        NSString *source=[NSString stringWithFormat:@"with timeout of 3 seconds\ntell application id \"com.spotify.client\"\n%@\nreturn {name of current track, artist of current track, album of current track, player state as string, player position, duration of current track, artwork url of current track, shuffling, repeating, id of current track}\nend tell\nend timeout",commands[action]];
        NSDictionary *error;
        NSAppleEventDescriptor *result=[[[NSAppleScript alloc]initWithSource:source]executeAndReturnError:&error];
        if(!result||result.numberOfItems<6)return strdup("{\"status\":\"Spotify unavailable. Check playback and Automation access.\"}");
        NSDictionary *track=@{@"title":[result descriptorAtIndex:1].stringValue?:@"",@"artist":[result descriptorAtIndex:2].stringValue?:@"",@"album":[result descriptorAtIndex:3].stringValue?:@"",@"playing":@([[result descriptorAtIndex:4].stringValue isEqual:@"playing"]),@"position":@([result descriptorAtIndex:5].doubleValue),@"duration":@([result descriptorAtIndex:6].doubleValue/1000.),@"artwork":[result descriptorAtIndex:7].stringValue?:@"",@"shuffle":@([result descriptorAtIndex:8].booleanValue),@"repeat":@([result descriptorAtIndex:9].booleanValue),@"uri":[result descriptorAtIndex:10].stringValue?:@""};
        NSData *data=[NSJSONSerialization dataWithJSONObject:track options:0 error:nil];
        return strdup([[NSString alloc]initWithData:data encoding:NSUTF8StringEncoding].UTF8String);
    }
}

#import <IOKit/ps/IOPowerSources.h>
#import <mach/mach.h>

char *ew_extra_metrics(void) {
    @autoreleasepool {
        NSMutableDictionary *result=[NSMutableDictionary new];
        static NSString *graphics;
        static dispatch_once_t once;
        dispatch_once(&once,^{graphics=MTLCreateSystemDefaultDevice().name;});
        if(graphics)result[@"gpuName"]=graphics;
        NSProcessInfo *info=NSProcessInfo.processInfo;
        NSArray *thermal=@[@"Nominal",@"Fair",@"Serious",@"Critical"];
        NSInteger t=info.thermalState;
        if(t>=0 && t<(NSInteger)thermal.count) result[@"thermal"]=thermal[t];
        NSDictionary *stats=nil;
        CFTypeRef snapshot=IOPSCopyPowerSourcesInfo();
        if(snapshot){
            CFArrayRef sources=IOPSCopyPowerSourcesList(snapshot);
            if(sources){
                for(id item in (__bridge NSArray *)sources){
                    NSDictionary *ps=(__bridge NSDictionary *)IOPSGetPowerSourceDescription(snapshot,(__bridge CFTypeRef)item);
                    if([ps[@"Type"] isEqual:@"InternalBattery"]){stats=[ps copy];break;}
                }
                CFRelease(sources);
            }
            CFRelease(snapshot);
        }
        if(stats){
            double max=[stats[@"Max Capacity"] doubleValue];
            if(max>0)result[@"battery"]=@(100*[stats[@"Current Capacity"] doubleValue]/max);
            result[@"power"]=stats[@"Power Source State"]?:@"";
            result[@"charging"]=stats[@"Is Charging"]?:@NO;
        }
        mach_port_t host=mach_host_self();vm_size_t pageSize=0;vm_statistics64_data_t vm={0};
        mach_msg_type_number_t count=HOST_VM_INFO64_COUNT;
        if(host_page_size(host,&pageSize)==KERN_SUCCESS&&host_statistics64(host,HOST_VM_INFO64,(host_info64_t)&vm,&count)==KERN_SUCCESS){
            result[@"wired"]=@((uint64_t)vm.wire_count*pageSize);
            result[@"compressed"]=@((uint64_t)vm.compressor_page_count*pageSize);
        }
        mach_port_deallocate(mach_task_self(),host);
        NSData *payload=[NSJSONSerialization dataWithJSONObject:result options:0 error:nil];
        return strdup([[NSString alloc]initWithData:payload encoding:NSUTF8StringEncoding].UTF8String);
    }
}

// Apps with a Dock icon, for the Szenen widget's helper.
int ew_open_apps(void) {
    @autoreleasepool {
        int count=0;
        for(NSRunningApplication *app in NSWorkspace.sharedWorkspace.runningApplications)
            if(app.activationPolicy==NSApplicationActivationPolicyRegular)count++;
        return count;
    }
}

void ew_preview_size(void *pointer, bool vertical) {
    NSWindow *window=(__bridge NSWindow *)pointer;
    NSRect previous=window.frame;
    NSRect available=(window.screen ?: NSScreen.mainScreen).visibleFrame;
    CGFloat ratio=vertical?9.0/32.0:32.0/9.0;
    NSSize current=[window contentRectForFrameRect:previous].size;
    CGFloat maxHeight=available.size.height-(previous.size.height-current.height);
    CGFloat span=MAX(current.width,current.height);
    CGFloat w=MIN(available.size.width,MIN((vertical?span*ratio:span),maxHeight*ratio));
    NSSize content=NSMakeSize(w,w/ratio);
    window.contentMinSize=NSZeroSize;
    window.resizeIncrements=NSMakeSize(1,1);
    NSRect next=[window frameRectForContentRect:(NSRect){NSZeroPoint,content}];
    next.origin.x=MAX(NSMinX(available),MIN(NSMaxX(available)-next.size.width,NSMidX(previous)-next.size.width/2));
    next.origin.y=MAX(NSMinY(available),MIN(NSMaxY(available)-next.size.height,NSMidY(previous)-next.size.height/2));
    [window setFrame:next display:YES];
    window.contentMinSize=NSMakeSize(vertical?90:320,vertical?320:90);
    window.contentAspectRatio=NSMakeSize(vertical?9:32,vertical?32:9);
}

char *ew_display_uuid(CGDirectDisplayID display) {
    CFUUIDRef uuid=CGDisplayCreateUUIDFromDisplayID(display);
    if(!uuid)return NULL;
    NSString *s=CFBridgingRelease(CFUUIDCreateString(NULL,uuid));
    CFRelease(uuid);
    return strdup(s.UTF8String);
}
char *ew_display_name(CGDirectDisplayID display) {
    @autoreleasepool {
        for(NSScreen *s in NSScreen.screens)
            if([s.deviceDescription[@"NSScreenNumber"] unsignedIntValue]==display)return strdup(s.localizedName.UTF8String);
        return NULL;
    }
}

// Desktop pins (src/spaces.rs). macOS has no public Spaces API, so the Spaces list and
// the active Space come from SkyLight, read-only and looked up at run time: when a symbol
// is missing, ew_spaces_json returns NULL and Dashledge offers Every Space only.
#include <dlfcn.h>
typedef int (*EwMainConnection)(void);
typedef uint64_t (*EwActiveSpace)(int);
typedef CFArrayRef (*EwManagedSpaces)(int);
char *ew_spaces_json(void) {
    @autoreleasepool {
        void *sky=dlopen("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight",RTLD_LAZY);
        if(!sky)return NULL;
        EwMainConnection connection=(EwMainConnection)dlsym(sky,"CGSMainConnectionID");
        EwActiveSpace active=(EwActiveSpace)dlsym(sky,"CGSGetActiveSpace");
        EwManagedSpaces managed=(EwManagedSpaces)dlsym(sky,"CGSCopyManagedDisplaySpaces");
        if(!connection||!active||!managed)return NULL;
        int cid=connection();
        CFArrayRef copied=managed(cid);
        if(!copied)return NULL;
        NSArray *displays=CFBridgingRelease(copied);
        NSMutableArray *out=[NSMutableArray array];
        for(NSDictionary *display in displays){
            if(![display isKindOfClass:NSDictionary.class])continue;
            NSMutableArray *spaces=[NSMutableArray array];
            for(NSDictionary *space in display[@"Spaces"]){
                if(![space isKindOfClass:NSDictionary.class])continue;
                NSNumber *id64=space[@"id64"]?:space[@"ManagedSpaceID"];
                NSString *uuid=[space[@"uuid"] isKindOfClass:NSString.class]?space[@"uuid"]:@"";
                [spaces addObject:@{@"id":id64?:@0,@"uuid":uuid,@"type":space[@"type"]?:@0}];
            }
            NSDictionary *current=display[@"Current Space"];
            NSString *name=[display[@"Display Identifier"] isKindOfClass:NSString.class]?display[@"Display Identifier"]:@"";
            [out addObject:@{@"display":name,@"current":([current isKindOfClass:NSDictionary.class]?current[@"id64"]:nil)?:@0,@"spaces":spaces}];
        }
        NSDictionary *result=@{@"active":@(active(cid)),@"displays":out};
        NSData *data=[NSJSONSerialization dataWithJSONObject:result options:0 error:nil];
        return data?strdup([[NSString alloc]initWithData:data encoding:NSUTF8StringEncoding].UTF8String):NULL;
    }
}

// Calls back whenever the user switches Space, on the main thread.
void ew_watch_spaces(void (*changed)(void)) {
    static id observer;
    if(observer||!changed)return;
    observer=[NSWorkspace.sharedWorkspace.notificationCenter addObserverForName:NSWorkspaceActiveSpaceDidChangeNotification
        object:nil queue:NSOperationQueue.mainQueue usingBlock:^(__unused NSNotification *note){changed();}];
}

// A pinned page or widget's window: just above the desktop icons (or floating, for
// "Above windows"), out of the window cycle, still in Mission Control. A window that
// doesn't join all Spaces stays on the Space where it was first shown, which is how a
// pin lands on its Space. ⌥ Option-drag moves it: a drag that starts in a widget's
// sandboxed frame never reaches the page, so the app's own event monitor starts it.
static NSHashTable *desktopWindows;
void ew_desktop_window(void *pointer, bool every_space, bool above) {
    NSWindow *window=(__bridge NSWindow *)pointer;
    if(!desktopWindows){
        desktopWindows=[NSHashTable weakObjectsHashTable];
        // Dashledge moves the window itself. A system window drag (performWindowDrag…)
        // with ⌥ held is macOS's tiling gesture and snaps the window to half the screen.
        static __weak NSWindow *dragging;
        static NSPoint grab;
        NSEventMask mask=NSEventMaskLeftMouseDown|NSEventMaskLeftMouseDragged|NSEventMaskLeftMouseUp;
        [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *event){
            NSPoint mouse=NSEvent.mouseLocation;
            switch(event.type){
                case NSEventTypeLeftMouseDown:
                    if((event.modifierFlags&NSEventModifierFlagOption)&&event.window&&[desktopWindows containsObject:event.window]){
                        dragging=event.window;
                        grab=NSMakePoint(mouse.x-dragging.frame.origin.x,mouse.y-dragging.frame.origin.y);
                        return nil;
                    }
                    return event;
                case NSEventTypeLeftMouseDragged:
                    if(!dragging)return event;
                    [dragging setFrameOrigin:NSMakePoint(round(mouse.x-grab.x),round(mouse.y-grab.y))];
                    return nil;
                case NSEventTypeLeftMouseUp:
                    if(!dragging)return event;
                    dragging=nil;
                    return nil;
                default:
                    return event;
            }
        }];
    }
    [desktopWindows addObject:window];
    window.level=above?NSFloatingWindowLevel:CGWindowLevelForKey(kCGDesktopIconWindowLevelKey)+1;
    NSWindowCollectionBehavior behavior=NSWindowCollectionBehaviorStationary|NSWindowCollectionBehaviorIgnoresCycle|NSWindowCollectionBehaviorFullScreenNone;
    if(every_space)behavior|=NSWindowCollectionBehaviorCanJoinAllSpaces;
    window.collectionBehavior=behavior;
    window.hasShadow=NO;
}

// Keeps a pinned window at its widget's shape, so resizing scales the widget instead of
// leaving bars, and fixes the current size now, keeping the width and the top edge.
void ew_window_aspect(void *pointer, double w, double h) {
    NSWindow *window=(__bridge NSWindow *)pointer;
    if(!(w>0&&h>0))return;
    window.contentAspectRatio=NSMakeSize(w,h);
    NSRect content=[window contentRectForFrameRect:window.frame];
    CGFloat height=round(content.size.width*h/w);
    if(fabs(height-content.size.height)<1)return;
    CGFloat top=NSMaxY(content);
    content.size.height=height;
    content.origin.y=top-height;
    [window setFrame:[window frameRectForContentRect:content] display:YES];
}
