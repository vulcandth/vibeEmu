// The controller's engine targets its grips. A generic CHHapticEngine
// would target the computer instead. Called only from the app's input thread.
#import <CoreHaptics/CoreHaptics.h>
#import <GameController/GameController.h>
#include <stdbool.h>

API_AVAILABLE(macos(11.0))
@interface VibeCartridgeMotor : NSObject
@property(nonatomic, strong) CHHapticEngine *engine;
@property(nonatomic, strong) id<CHHapticPatternPlayer> player;
@end

@implementation VibeCartridgeMotor
@end

void *vibe_motor_open(const char *name, bool onlyPad) {
    @autoreleasepool {
        if (@available(macOS 11.0, *)) {
            NSArray<GCController *> *pads = GCController.controllers;
            NSString *product = [NSString stringWithUTF8String:name];
            GCController *target = nil;
            for (GCController *pad in pads) {
                if ((onlyPad && pads.count == 1) || [pad.vendorName isEqualToString:product]) {
                    if (target) return NULL;
                    target = pad;
                }
            }
            CHHapticEngine *engine = [target.haptics createEngineWithLocality:GCHapticsLocalityDefault];
            if (!engine) return NULL;
            VibeCartridgeMotor *motor = [VibeCartridgeMotor new];
            motor.engine = engine;
            return (__bridge_retained void *)motor;
        }
        return NULL;
    }
}

void vibe_motor_stop(void *handle) {
    if (@available(macOS 11.0, *)) {
        VibeCartridgeMotor *motor = (__bridge VibeCartridgeMotor *)handle;
        [motor.player stopAtTime:CHHapticTimeImmediate error:NULL];
        motor.player = nil;
    }
}

void vibe_motor_play(void *handle, float strength, double seconds) {
    @autoreleasepool {
        if (@available(macOS 11.0, *)) {
            VibeCartridgeMotor *motor = (__bridge VibeCartridgeMotor *)handle;
            // Starting an already running engine is a no-op. The system can
            // stop it between pulses when the app goes into the background.
            if (![motor.engine startAndReturnError:NULL]) return;
            CHHapticEventParameter *level = [[CHHapticEventParameter alloc]
                initWithParameterID:CHHapticEventParameterIDHapticIntensity value:strength];
            CHHapticEvent *event = [[CHHapticEvent alloc]
                initWithEventType:CHHapticEventTypeHapticContinuous
                parameters:@[level] relativeTime:0 duration:seconds];
            CHHapticPattern *pattern = [[CHHapticPattern alloc]
                initWithEvents:@[event] parameters:@[] error:NULL];
            if (!pattern) return;
            vibe_motor_stop(handle);
            motor.player = [motor.engine createPlayerWithPattern:pattern error:NULL];
            [motor.player startAtTime:CHHapticTimeImmediate error:NULL];
        }
    }
}

void vibe_motor_close(void *handle) {
    if (@available(macOS 11.0, *)) {
        VibeCartridgeMotor *motor = (__bridge_transfer VibeCartridgeMotor *)handle;
        [motor.engine stopWithCompletionHandler:nil];
    }
}
