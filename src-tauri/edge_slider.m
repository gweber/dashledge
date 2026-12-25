// The Edge's brightness slider in the menu bar's menu (src/edge_power.rs). Tauri's menus have
// no sliders, so this adds one to the menu the status item already shows. Main thread only,
// except ew_brightness_show.
#import <AppKit/AppKit.h>

void ew_brightness_show(int percent);

@interface EdgeBrightness : NSObject
@property(strong) NSMenuItem *item;
@property(strong) NSSlider *slider;
@property(strong) NSTextField *title, *value;
@property void (*changed)(int);
@property void (*opened)(void);
@end
@implementation EdgeBrightness
- (void)moved:(NSSlider *)slider {
    [self label];
    self.changed((int)lround(slider.doubleValue));
}
// A checkmark on any item moves the text of all of them to the right; the slider goes along.
- (void)menuOpened:(__unused NSNotification *)note {
    CGFloat left=14,right=NSWidth(self.item.view.frame)-14;
    for(NSMenuItem *item in self.item.menu.itemArray)if(!item.hidden&&item.state!=NSControlStateValueOff)left=27;
    [self.title setFrameOrigin:NSMakePoint(left,NSMinY(self.title.frame))];
    self.slider.frame=NSMakeRect(left,NSMinY(self.slider.frame),right-left,NSHeight(self.slider.frame));
    self.opened();
}
- (void)label {
    self.value.stringValue=self.slider.enabled?[NSString stringWithFormat:@"%ld%%",lround(self.slider.doubleValue)]:@"";
}
@end
static EdgeBrightness *brightness;

// Adds the slider at `index`. `changed` gets each new value in percent while it's dragged;
// `opened` runs whenever the menu opens, to read what the Edge is set to.
void ew_brightness_slider(void *status_item, long index, void (*changed)(int), void (*opened)(void)) {
    NSMenu *menu=((__bridge NSStatusItem *)status_item).menu;
    if(!menu||brightness||index>menu.numberOfItems)return;
    EdgeBrightness *b=[EdgeBrightness new];
    b.changed=changed;
    b.opened=opened;
    b.title=[NSTextField labelWithString:@"Edge Brightness"];
    b.value=[NSTextField labelWithString:@""];
    b.title.font=[NSFont menuFontOfSize:0];
    b.value.font=[NSFont monospacedDigitSystemFontOfSize:NSFont.smallSystemFontSize weight:NSFontWeightRegular];
    b.value.textColor=NSColor.secondaryLabelColor;
    b.value.alignment=NSTextAlignmentRight;
    b.slider=[NSSlider sliderWithValue:0 minValue:0 maxValue:100 target:b action:@selector(moved:)];
    b.slider.continuous=YES;
    b.slider.accessibilityLabel=@"Edge Brightness";
    // The menu's own width, with the insets its other items have.
    NSView *view=[[NSView alloc]initWithFrame:NSMakeRect(0,0,240,46)];
    view.autoresizingMask=NSViewWidthSizable;
    b.title.frame=NSMakeRect(14,25,150,18);
    b.value.frame=NSMakeRect(170,26,56,16);
    b.value.autoresizingMask=NSViewMinXMargin;
    b.slider.frame=NSMakeRect(14,3,212,20);
    b.slider.autoresizingMask=NSViewWidthSizable;
    for(NSView *part in @[b.title,b.value,b.slider])[view addSubview:part];
    b.item=[NSMenuItem new];
    b.item.view=view;
    [menu insertItem:b.item atIndex:index];
    [NSNotificationCenter.defaultCenter addObserver:b selector:@selector(menuOpened:) name:NSMenuDidBeginTrackingNotification object:menu];
    brightness=b;
    ew_brightness_show(-1);
}

// Shows what the Edge is set to, in percent, or greys the slider out for a negative value.
// The main queue also runs while a menu is open.
void ew_brightness_show(int percent) {
    dispatch_async(dispatch_get_main_queue(),^{
        // The user's hand comes first: what was read before is old by now.
        if(!brightness||(brightness.slider.enabled&&(NSEvent.pressedMouseButtons&1)))return;
        brightness.slider.enabled=percent>=0;
        brightness.title.textColor=percent>=0?NSColor.labelColor:NSColor.disabledControlTextColor;
        if(percent>=0)brightness.slider.doubleValue=percent;
        [brightness label];
    });
}
