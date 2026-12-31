// Native iOS in-app WKWebView authentication sheet for SpotiRust.
// Automatically captures:
//   mode == 0 (Spotify): HttpOnly cookie `sp_dc` from WKHTTPCookieStore
//   mode == 1 (Yandex):  OAuth `access_token` from redirect URL / location.hash

#import <AVFoundation/AVFoundation.h>
#import <AVKit/AVKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <CoreMedia/CoreMedia.h>
#import <Foundation/Foundation.h>
#import <MediaPlayer/MediaPlayer.h>
#import <UIKit/UIKit.h>
#import <WebKit/WebKit.h>
#import <math.h>
#import <objc/runtime.h>
#import <stdatomic.h>
#import <stdlib.h>
#import <string.h>

static BOOL gCinemaActive = NO;
void spotirust_ios_set_cinema_active(int active);
void spotirust_ios_cinema_start_native_pip(const char *url_utf8, double position_sec);
void spotirust_ios_cinema_stop_native_pip(void);

// MARK: - App Group WidgetKit Bridge (`group.com.spotirust.shared`)

static NSString *const kSpotiRustAppGroupId = @"group.com.spotirust.shared";
static CFStringRef const kSpotiRustWidgetCmdNotif = CFSTR("com.spotirust.widget.command");

static NSLock *gWidgetLock = nil;
static NSMutableArray<NSString *> *gWidgetCmdQueue = nil;
static NSMutableDictionary<NSString *, NSString *> *gWidgetCoverCache = nil;
static NSMutableDictionary *gLastWidgetStateDict = nil;
static double gLastWidgetCmdTs = 0.0;

static void spotirust_widget_init_globals(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        gWidgetLock = [[NSLock alloc] init];
        gWidgetCmdQueue = [NSMutableArray array];
        gWidgetCoverCache = [NSMutableDictionary dictionary];
    });
}

static NSURL * _Nullable spotirust_widget_container_dir(void) {
    NSFileManager *fm = [NSFileManager defaultManager];
    NSURL *groupURL = [fm containerURLForSecurityApplicationGroupIdentifier:kSpotiRustAppGroupId];
    if (groupURL) {
        return groupURL;
    }
    NSURL *caches = [[fm URLsForDirectory:NSCachesDirectory inDomains:NSUserDomainMask] firstObject];
    if (!caches) {
        return nil;
    }
    NSURL *fallback = [caches URLByAppendingPathComponent:@"SpotiRustWidget" isDirectory:YES];
    [fm createDirectoryAtURL:fallback withIntermediateDirectories:YES attributes:nil error:nil];
    return fallback;
}

static void spotirust_enqueue_widget_cmd(NSString * _Nullable cmd) {
    if (!cmd || cmd.length == 0) return;
    spotirust_widget_init_globals();
    [gWidgetLock lock];
    if (gWidgetCmdQueue.count < 32) {
        [gWidgetCmdQueue addObject:[cmd copy]];
    }
    [gWidgetLock unlock];
}

static void spotirust_handle_deep_link_url(NSURL * _Nullable url) {
    if (!url) return;
    if (![[url.scheme lowercaseString] isEqualToString:@"spotirust"]) return;
    NSString *host = [url.host lowercaseString] ?: @"";
    if ([host isEqualToString:@"playpause"] || [host isEqualToString:@"next"] ||
        [host isEqualToString:@"prev"] || [host isEqualToString:@"open"]) {
        spotirust_enqueue_widget_cmd(host);
    } else if ([host isEqualToString:@"recent"]) {
        NSString *path = [url.path stringByTrimmingCharactersInSet:[NSCharacterSet characterSetWithCharactersInString:@"/"]];
        if (path.length > 0) {
            spotirust_enqueue_widget_cmd([NSString stringWithFormat:@"recent:%@", path]);
        }
    }
}

static void spotirust_ingest_widget_command_file(void) {
    spotirust_widget_init_globals();
    NSURL *dir = spotirust_widget_container_dir();
    if (!dir) return;
    NSURL *cmdURL = [dir URLByAppendingPathComponent:@"widget_command.json"];
    NSData *data = [NSData dataWithContentsOfURL:cmdURL];
    if (!data) return;
    id obj = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if (![obj isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *dict = (NSDictionary *)obj;
    NSString *action = [dict[@"action"] isKindOfClass:[NSString class]] ? dict[@"action"] : nil;
    double ts = [dict[@"ts"] respondsToSelector:@selector(doubleValue)] ? [dict[@"ts"] doubleValue] : 0.0;
    double now = [[NSDate date] timeIntervalSince1970];
    if (!action || action.length == 0) return;
    [gWidgetLock lock];
    BOOL fresh = (ts > gLastWidgetCmdTs) && (now - ts < 120.0);
    if (fresh) {
        gLastWidgetCmdTs = ts;
        if (gWidgetCmdQueue.count < 32) {
            [gWidgetCmdQueue addObject:[action copy]];
        }
    }
    [gWidgetLock unlock];
}

static void spotirust_darwin_widget_cb(
    CFNotificationCenterRef center,
    void *observer,
    CFNotificationName name,
    const void *object,
    CFDictionaryRef userInfo
) {
    (void)center; (void)observer; (void)name; (void)object; (void)userInfo;
    spotirust_ingest_widget_command_file();
}

static NSString * _Nullable spotirust_dominant_hex_from_data(NSData * _Nullable imgData) {
    if (!imgData) return nil;
    UIImage *img = [UIImage imageWithData:imgData];
    CGImageRef cgImg = img.CGImage;
    if (!cgImg) return nil;
    const size_t dim = 16;
    uint8_t rgba[dim * dim * 4];
    memset(rgba, 0, sizeof(rgba));
    CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
    CGContextRef ctx = CGBitmapContextCreate(rgba, dim, dim, 8, dim * 4, cs,
                                             kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
    CGColorSpaceRelease(cs);
    if (!ctx) return nil;
    CGContextDrawImage(ctx, CGRectMake(0, 0, dim, dim), cgImg);
    CGContextRelease(ctx);

    double sumR = 0, sumG = 0, sumB = 0, totalW = 0;
    for (size_t i = 0; i < dim * dim; i++) {
        double r = rgba[i * 4 + 0];
        double g = rgba[i * 4 + 1];
        double b = rgba[i * 4 + 2];
        double mx = fmax(r, fmax(g, b));
        double mn = fmin(r, fmin(g, b));
        double sat = (mx > 1.0) ? ((mx - mn) / mx) : 0.0;
        double lum = (r + g + b) / 3.0;
        if (lum < 22.0 || lum > 235.0) continue;
        double w = 0.25 + sat * 2.2;
        sumR += r * w;
        sumG += g * w;
        sumB += b * w;
        totalW += w;
    }
    if (totalW <= 0.01) return nil;
    int rr = (int)fmax(28.0, fmin(220.0, sumR / totalW));
    int gg = (int)fmax(28.0, fmin(220.0, sumG / totalW));
    int bb = (int)fmax(28.0, fmin(220.0, sumB / totalW));
    return [NSString stringWithFormat:@"#%02X%02X%02X", rr, gg, bb];
}

static BOOL spotirust_swizzled_open_url(id self, SEL _cmd, UIApplication *app, NSURL *url, NSDictionary *options) {
    spotirust_handle_deep_link_url(url);
    return YES;
}

static void spotirust_install_url_scheme_hook(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        id<UIApplicationDelegate> delegate = [UIApplication sharedApplication].delegate;
        if (!delegate) return;
        Class cls = object_getClass(delegate);
        SEL sel = @selector(application:openURL:options:);
        if (!class_getInstanceMethod(cls, sel)) {
            class_addMethod(cls, sel, (IMP)spotirust_swizzled_open_url, "B@:@@@");
        }
    });
}

void spotirust_ios_update_widget(const char * _Nullable json_utf8, const char * _Nullable cover_url_utf8) {
    if (!json_utf8) return;
    spotirust_widget_init_globals();
    NSString *jsonStr = [NSString stringWithUTF8String:json_utf8];
    NSString *coverStr = cover_url_utf8 ? [NSString stringWithUTF8String:cover_url_utf8] : @"";
    if (!jsonStr) return;

    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        NSURL *dir = spotirust_widget_container_dir();
        if (!dir) return;

        NSData *rawData = [jsonStr dataUsingEncoding:NSUTF8StringEncoding];
        id parsed = rawData ? [NSJSONSerialization JSONObjectWithData:rawData options:NSJSONReadingMutableContainers error:nil] : nil;
        NSMutableDictionary *stateDict = [parsed isKindOfClass:[NSMutableDictionary class]] ? parsed : nil;

        if (stateDict) {
            [gWidgetLock lock];
            gLastWidgetStateDict = [stateDict mutableCopy];
            [gWidgetLock unlock];
        }

        NSURL *stateURL = [dir URLByAppendingPathComponent:@"widget_state.json"];
        if (rawData) {
            [rawData writeToURL:stateURL atomically:YES];
        }

        // Download main track cover (if changed) + extract Apple Music dominant accent color
        if (coverStr.length > 8 && ([coverStr hasPrefix:@"https://"] || [coverStr hasPrefix:@"http://"])) {
            [gWidgetLock lock];
            NSString *prevCover = gWidgetCoverCache[@"widget_cover.jpg"];
            BOOL needMain = ![prevCover isEqualToString:coverStr];
            if (needMain) {
                gWidgetCoverCache[@"widget_cover.jpg"] = coverStr;
            }
            [gWidgetLock unlock];

            if (needMain) {
                NSURL *u = [NSURL URLWithString:coverStr];
                if (u) {
                    [[[NSURLSession sharedSession] dataTaskWithURL:u completionHandler:^(NSData *data, NSURLResponse *resp, NSError *err) {
                        if (err || data.length < 256) return;
                        NSURL *outFile = [dir URLByAppendingPathComponent:@"widget_cover.jpg"];
                        [data writeToURL:outFile atomically:YES];
                        NSString *hex = spotirust_dominant_hex_from_data(data);
                        if (hex) {
                            [gWidgetLock lock];
                            if (gLastWidgetStateDict) {
                                gLastWidgetStateDict[@"accent_hex"] = hex;
                                NSData *updated = [NSJSONSerialization dataWithJSONObject:gLastWidgetStateDict options:0 error:nil];
                                if (updated) {
                                    [updated writeToURL:stateURL atomically:YES];
                                }
                            }
                            [gWidgetLock unlock];
                        }
                    }] resume];
                }
            }
        }

        // Download up to 4 recent item thumbnails
        NSArray *recents = [stateDict[@"recent"] isKindOfClass:[NSArray class]] ? stateDict[@"recent"] : nil;
        for (id item in recents) {
            if (![item isKindOfClass:[NSDictionary class]]) continue;
            NSString *rUrl = [item[@"cover_url"] isKindOfClass:[NSString class]] ? item[@"cover_url"] : nil;
            NSString *rFile = [item[@"cover_file"] isKindOfClass:[NSString class]] ? item[@"cover_file"] : nil;
            if (rUrl.length < 9 || rFile.length < 4) continue;
            if (![rUrl hasPrefix:@"https://"] && ![rUrl hasPrefix:@"http://"]) continue;

            [gWidgetLock lock];
            NSString *prev = gWidgetCoverCache[rFile];
            BOOL need = ![prev isEqualToString:rUrl];
            if (need) {
                gWidgetCoverCache[rFile] = rUrl;
            }
            [gWidgetLock unlock];

            if (need) {
                NSURL *u = [NSURL URLWithString:rUrl];
                if (u) {
                    [[[NSURLSession sharedSession] dataTaskWithURL:u completionHandler:^(NSData *data, NSURLResponse *resp, NSError *err) {
                        if (err || data.length < 256) return;
                        NSURL *outFile = [dir URLByAppendingPathComponent:rFile];
                        [data writeToURL:outFile atomically:YES];
                    }] resume];
                }
            }
        }
    });
}

char * _Nullable spotirust_ios_pop_widget_command(void) {
    spotirust_widget_init_globals();
    NSString *cmd = nil;
    [gWidgetLock lock];
    if (gWidgetCmdQueue.count > 0) {
        cmd = gWidgetCmdQueue[0];
        [gWidgetCmdQueue removeObjectAtIndex:0];
    }
    [gWidgetLock unlock];
    if (!cmd) return NULL;
    const char *utf8 = [cmd UTF8String];
    return utf8 ? strdup(utf8) : NULL;
}

// MARK: - Native iOS Lock Screen Controls (`MPRemoteCommandCenter` + `MPNowPlayingInfoCenter`)
// Explicitly disables `skipBackwardCommand`, `skipForwardCommand`, `seekBackwardCommand`, `seekForwardCommand`
// and enables `previousTrackCommand` / `nextTrackCommand` with priority over `WKWebView`'s internal `AVPlayer`.

static NSLock *gMediaLock = nil;
static NSMutableArray<NSString *> *gMediaEventQueue = nil;
static NSMutableDictionary<NSString *, id> *gNowPlayingInfo = nil;
static NSString *gNowPlayingCoverURL = nil;
static UIImage *gNowPlayingArtworkImage = nil;
static NSMutableDictionary<NSString *, id> *gNextTrackInfo = nil;
static NSString *gNextCoverURL = nil;
static UIImage *gNextArtworkImage = nil;
static NSMutableDictionary<NSString *, id> *gPrevTrackInfo = nil;
static NSString *gPrevCoverURL = nil;
static UIImage *gPrevArtworkImage = nil;
static NSMutableArray *gRemoteCommandTokens = nil;
static BOOL gRemoteCommandsBound = NO;
static BOOL gAudioSessionActivatedOnce = NO;
static BOOL gLastKnownPlaying = NO;
static uint64_t gActiveMediaGen = 0;
static uint64_t gIgnoreMediaGen = 0;
static NSString *gActiveTrackId = nil;
static BOOL gTrackConfirmedPlaying = NO;
static __weak WKWebView *gMainWebView = nil;
static UIBackgroundTaskIdentifier gBgResolveTaskId = 0;
static BOOL gBgResolveTaskActive = NO;
static uint64_t gBgResolveTaskGen = 0;
static BOOL gSkipResolveInFlight = NO;

static void spotirust_activate_playback_session(BOOL forceReactivate);
static void spotirust_ios_apply_now_playing_main(void);
static void spotirust_ios_enforce_remote_commands_main(BOOL forceRebind);
static void spotirust_enqueue_media_event(NSString *ev);
static void spotirust_enqueue_media_event_coalesced(NSString *prefix, NSString *ev);
static void spotirust_drop_queued_media_events(NSArray<NSString *> *types);
static void spotirust_ios_begin_bg_resolve_task_main(void);
static void spotirust_ios_schedule_bg_task_grace_end_main(void);
void spotirust_ios_media_set_track_metadata(
    uint64_t gen,
    const char * _Nullable track_id_utf8,
    const char * _Nullable title_utf8,
    const char * _Nullable artist_utf8,
    const char * _Nullable album_utf8,
    const char * _Nullable cover_url_utf8,
    double duration_sec
);
void spotirust_ios_media_set_track_playback_ex(
    uint64_t gen,
    const char * _Nullable track_id_utf8,
    int is_playing,
    double position_sec,
    double duration_sec,
    int force_enforce
);

// MARK: - Native Dual-Deck Audio Engine (`AVAudioEngine` + `AVAudioUnitTimePitch` + `AVAudioUnitEQ`)
// 100% lock-free deck lifecycle: NEVER hold any lock across [playerNode stop/pause/play/scheduleBuffer]
// or [engine startAndReturnError:]. AVFoundation invokes scheduleBuffer completionHandlers synchronously
// inside [playerNode stop], so completion handlers check atomic _deckGen[deck] first and return
// immediately with zero locks.

@interface SpotiRustDualDeckEngine : NSObject {
    AVAudioEngine *_engine;
    AVAudioFormat *_canonicalFormat;
    NSArray<AVAudioPlayerNode *> *_players;
    NSArray<AVAudioUnitTimePitch *> *_timePitches;
    NSArray<AVAudioUnitEQ *> *_eqs;
    _Atomic BOOL _graphBuilt;
    _Atomic BOOL _shouldBeRunning;
    _Atomic BOOL _userPaused;
    _Atomic BOOL _osInterrupted;
    _Atomic BOOL _wasPlayingBeforeInterruption;
    _Atomic BOOL _deckActive[2];
    _Atomic uint64_t _deckGen[2];
    _Atomic int32_t _pendingBuffers[2];
    _Atomic int64_t _queuedFrames[2];
    _Atomic int64_t _playedFrames[2];
    _Atomic float _deckVolume[2];
    _Atomic float _deckRate[2];
    _Atomic float _deckLowEqDb[2];
    _Atomic float _deckMidEqDb[2];
    _Atomic int _primaryDeck;
    _Atomic uint64_t _seekGen;
    _Atomic double _seekGuardUntil;
}
+ (instancetype)shared;
- (BOOL)hasAnyActiveDeck;
- (BOOL)isActivelyPlaying;
- (BOOL)isUserPaused;
- (void)startDeck:(int)deck sampleRate:(double)sampleRate channels:(int)channels gen:(uint64_t)playGen trackId:(NSString *)trackId;
- (int)pushPcmToDeck:(int)deck samples:(const float * _Nullable)ptr frames:(uint32_t)frames;
- (void)setVolume:(float)vol forDeck:(int)deck;
- (void)setRate:(float)rate forDeck:(int)deck;
- (void)setLowEq:(float)gainDb forDeck:(int)deck;
- (void)setMidEq:(float)gainDb forDeck:(int)deck;
- (void)pauseEngineByUser:(BOOL)byUser;
- (void)resumeEngine;
- (void)stopDeck:(int)deck;
- (void)stopAllDecks;
- (int64_t)queuedFramesForDeck:(int)deck;
- (int64_t)playedFramesForDeck:(int)deck;
- (int32_t)pendingBuffersForDeck:(int)deck;
- (uint64_t)beginSeekToSeconds:(double)targetSec;
- (void)handleInterruptionBegan;
- (BOOL)handleInterruptionEnded;
- (void)handleRouteChange:(AVAudioSessionRouteChangeReason)reason;
- (void)updateActiveDeckMeta:(int)deck gen:(uint64_t)playGen trackId:(NSString *)trackId elapsed:(double)elapsedSec duration:(double)durationSec metaFlags:(int)metaFlags;
@end

@class SpotiRustAVEngine;

@implementation SpotiRustDualDeckEngine

+ (instancetype)shared {
    static SpotiRustDualDeckEngine *sDual = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        sDual = [[SpotiRustDualDeckEngine alloc] init];
    });
    return sDual;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        atomic_init(&_graphBuilt, NO);
        atomic_init(&_shouldBeRunning, NO);
        atomic_init(&_userPaused, NO);
        atomic_init(&_osInterrupted, NO);
        atomic_init(&_wasPlayingBeforeInterruption, NO);
        atomic_init(&_primaryDeck, 0);
        atomic_init(&_seekGen, 1);
        atomic_init(&_seekGuardUntil, 0.0);
        for (int i = 0; i < 2; i++) {
            atomic_init(&_deckActive[i], NO);
            atomic_init(&_deckGen[i], 1);
            atomic_init(&_pendingBuffers[i], 0);
            atomic_init(&_queuedFrames[i], 0);
            atomic_init(&_playedFrames[i], 0);
            atomic_init(&_deckVolume[i], 1.0f);
            atomic_init(&_deckRate[i], 1.0f);
            atomic_init(&_deckLowEqDb[i], 0.0f);
            atomic_init(&_deckMidEqDb[i], 0.0f);
        }
    }
    return self;
}

- (BOOL)hasAnyActiveDeck {
    return atomic_load_explicit(&_deckActive[0], memory_order_acquire)
        || atomic_load_explicit(&_deckActive[1], memory_order_acquire);
}

- (BOOL)isActivelyPlaying {
    if (!atomic_load_explicit(&_graphBuilt, memory_order_acquire)) return NO;
    if (atomic_load_explicit(&_userPaused, memory_order_acquire)) return NO;
    if (atomic_load_explicit(&_osInterrupted, memory_order_acquire)) return NO;
    if (!_engine.isRunning) return NO;
    for (int i = 0; i < 2; i++) {
        if (atomic_load_explicit(&_deckActive[i], memory_order_acquire) && _players[(NSUInteger)i].isPlaying) {
            return YES;
        }
    }
    return NO;
}

- (BOOL)isUserPaused {
    return atomic_load_explicit(&_userPaused, memory_order_acquire);
}

- (void)ensureGraphBuilt {
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)) return;
    static dispatch_once_t graphOnce;
    dispatch_once(&graphOnce, ^{
        self->_canonicalFormat = [[AVAudioFormat alloc] initStandardFormatWithSampleRate:44100.0 channels:2];
        self->_engine = [[AVAudioEngine alloc] init];

        NSMutableArray<AVAudioPlayerNode *> *players = [NSMutableArray arrayWithCapacity:2];
        NSMutableArray<AVAudioUnitTimePitch *> *tps = [NSMutableArray arrayWithCapacity:2];
        NSMutableArray<AVAudioUnitEQ *> *eqs = [NSMutableArray arrayWithCapacity:2];

        AVAudioMixerNode *mixer = self->_engine.mainMixerNode;
        for (int i = 0; i < 2; i++) {
            AVAudioPlayerNode *player = [[AVAudioPlayerNode alloc] init];
            AVAudioUnitTimePitch *tp = [[AVAudioUnitTimePitch alloc] init];
            tp.rate = atomic_load_explicit(&self->_deckRate[i], memory_order_acquire);
            tp.pitch = 0.0f;

            AVAudioUnitEQ *eq = [[AVAudioUnitEQ alloc] initWithNumberOfBands:2];
            AVAudioUnitEQFilterParameters *lowBand = eq.bands[0];
            lowBand.filterType = AVAudioUnitEQFilterTypeLowShelf;
            lowBand.frequency = 150.0f;
            lowBand.bandwidth = 1.0f;
            lowBand.gain = atomic_load_explicit(&self->_deckLowEqDb[i], memory_order_acquire);
            lowBand.bypass = NO;

            AVAudioUnitEQFilterParameters *midBand = eq.bands[1];
            midBand.filterType = AVAudioUnitEQFilterTypeParametric;
            midBand.frequency = 1500.0f;
            midBand.bandwidth = 1.2f;
            midBand.gain = atomic_load_explicit(&self->_deckMidEqDb[i], memory_order_acquire);
            midBand.bypass = NO;

            [self->_engine attachNode:player];
            [self->_engine attachNode:tp];
            [self->_engine attachNode:eq];

            [self->_engine connect:player to:tp format:self->_canonicalFormat];
            [self->_engine connect:tp to:eq format:self->_canonicalFormat];
            [self->_engine connect:eq to:mixer format:self->_canonicalFormat];

            player.volume = atomic_load_explicit(&self->_deckVolume[i], memory_order_acquire);

            [players addObject:player];
            [tps addObject:tp];
            [eqs addObject:eq];
        }

        self->_players = [players copy];
        self->_timePitches = [tps copy];
        self->_eqs = [eqs copy];
        [self->_engine prepare];
        atomic_store_explicit(&self->_graphBuilt, YES, memory_order_release);

        [[NSNotificationCenter defaultCenter] addObserver:self
                                                 selector:@selector(handleEngineConfigurationChange:)
                                                     name:AVAudioEngineConfigurationChangeNotification
                                                   object:self->_engine];
    });
}

- (BOOL)ensureEngineRunning {
    [self ensureGraphBuilt];
    if (_engine.isRunning) return YES;
    [_engine prepare];
    NSError *err = nil;
    BOOL ok = [_engine startAndReturnError:&err];
    if (!ok || err != nil) {
        NSLog(@"[AVAudioEngine] start failed: %@", err);
    }
    return ok;
}

- (void)handleEngineConfigurationChange:(NSNotification *)note {
    (void)note;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!atomic_load_explicit(&self->_graphBuilt, memory_order_acquire)) return;
        if (!atomic_load_explicit(&self->_shouldBeRunning, memory_order_acquire)) return;
        if (atomic_load_explicit(&self->_userPaused, memory_order_acquire)) return;
        if (atomic_load_explicit(&self->_osInterrupted, memory_order_acquire)) return;
        if (![self hasAnyActiveDeck]) return;

        spotirust_activate_playback_session(YES);

        if ([self ensureEngineRunning]) {
            for (int i = 0; i < 2; i++) {
                if (atomic_load_explicit(&self->_deckActive[i], memory_order_acquire)) {
                    AVAudioPlayerNode *p = self->_players[(NSUInteger)i];
                    p.volume = atomic_load_explicit(&self->_deckVolume[i], memory_order_acquire);
                    self->_timePitches[(NSUInteger)i].rate = atomic_load_explicit(&self->_deckRate[i], memory_order_acquire);
                    self->_timePitches[(NSUInteger)i].pitch = 0.0f;
                    self->_eqs[(NSUInteger)i].bands[0].gain = atomic_load_explicit(&self->_deckLowEqDb[i], memory_order_acquire);
                    self->_eqs[(NSUInteger)i].bands[1].gain = atomic_load_explicit(&self->_deckMidEqDb[i], memory_order_acquire);
                    if (!p.isPlaying) {
                        [p play];
                    }
                }
            }
            NSLog(@"[AVAudioEngine] restarted after AVAudioEngineConfigurationChangeNotification");
        }

        spotirust_ios_enforce_remote_commands_main(NO);
        spotirust_ios_apply_now_playing_main();
    });
}

- (void)startDeck:(int)deck sampleRate:(double)sampleRate channels:(int)channels gen:(uint64_t)playGen trackId:(NSString *)trackId {
    (void)sampleRate;
    (void)channels;
    if (deck < 0 || deck > 1) return;

    [self ensureGraphBuilt];
    if (!_engine.isRunning) {
        spotirust_activate_playback_session(YES);
    }
    spotirust_drop_queued_media_events(@[@"os_pause", @"pause"]);

    // 1. Lock-free flush: bump _deckGen and clear counters BEFORE [player stop]
    atomic_fetch_add_explicit(&_deckGen[deck], 1, memory_order_acq_rel);
    atomic_store_explicit(&_deckActive[deck], NO, memory_order_release);
    atomic_store_explicit(&_pendingBuffers[deck], 0, memory_order_release);
    atomic_store_explicit(&_queuedFrames[deck], 0, memory_order_release);
    atomic_store_explicit(&_playedFrames[deck], 0, memory_order_release);

    AVAudioPlayerNode *player = _players[(NSUInteger)deck];
    [player stop];

    // 2. Publish fresh generation and start player outside any lock
    atomic_fetch_add_explicit(&_deckGen[deck], 1, memory_order_acq_rel);
    atomic_store_explicit(&_pendingBuffers[deck], 0, memory_order_release);
    atomic_store_explicit(&_queuedFrames[deck], 0, memory_order_release);
    atomic_store_explicit(&_playedFrames[deck], 0, memory_order_release);
    atomic_store_explicit(&_primaryDeck, deck, memory_order_release);
    atomic_store_explicit(&_shouldBeRunning, YES, memory_order_release);
    atomic_store_explicit(&_userPaused, NO, memory_order_release);
    atomic_store_explicit(&_osInterrupted, NO, memory_order_release);
    atomic_store_explicit(&_wasPlayingBeforeInterruption, NO, memory_order_release);

    float vol = atomic_load_explicit(&_deckVolume[deck], memory_order_acquire);
    float rate = atomic_load_explicit(&_deckRate[deck], memory_order_acquire);
    float lowDb = atomic_load_explicit(&_deckLowEqDb[deck], memory_order_acquire);
    float midDb = atomic_load_explicit(&_deckMidEqDb[deck], memory_order_acquire);
    player.volume = vol;
    _timePitches[(NSUInteger)deck].rate = rate;
    _timePitches[(NSUInteger)deck].pitch = 0.0f;
    _eqs[(NSUInteger)deck].bands[0].gain = lowDb;
    _eqs[(NSUInteger)deck].bands[1].gain = midDb;

    atomic_store_explicit(&_deckActive[deck], YES, memory_order_release);

    if ([self ensureEngineRunning]) {
        [player play];
    }

    NSString *tidCopy = [trackId ?: @"" copy];
    dispatch_async(dispatch_get_main_queue(), ^{
        if (playGen > 0) {
            gActiveMediaGen = playGen;
            gIgnoreMediaGen = 0;
        }
        if (tidCopy.length > 0) {
            gActiveTrackId = tidCopy;
        }
        gTrackConfirmedPlaying = YES;
        gLastKnownPlaying = YES;
        gSkipResolveInFlight = NO;
        gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(rate);
        spotirust_ios_enforce_remote_commands_main(NO);
        spotirust_ios_apply_now_playing_main();
        spotirust_ios_schedule_bg_task_grace_end_main();
    });
}

- (int)pushPcmToDeck:(int)deck samples:(const float * _Nullable)ptr frames:(uint32_t)frames {
    if (deck < 0 || deck > 1 || !ptr || frames == 0) return 0;
    if (!atomic_load_explicit(&_graphBuilt, memory_order_acquire)) return 0;
    if (!atomic_load_explicit(&_deckActive[deck], memory_order_acquire)) return 0;

    uint64_t expectedGen = atomic_load_explicit(&_deckGen[deck], memory_order_acquire);
    AVAudioFormat *fmt = _canonicalFormat;
    if (!fmt) return 0;

    AVAudioPCMBuffer *buf = [[AVAudioPCMBuffer alloc] initWithPCMFormat:fmt frameCapacity:(AVAudioFrameCount)frames];
    if (!buf || !buf.floatChannelData) return 0;
    float *dstL = buf.floatChannelData[0];
    float *dstR = buf.floatChannelData[1];
    for (uint32_t i = 0; i < frames; i++) {
        dstL[i] = ptr[i * 2];
        dstR[i] = ptr[i * 2 + 1];
    }
    buf.frameLength = (AVAudioFrameCount)frames;

    if (!atomic_load_explicit(&_deckActive[deck], memory_order_acquire)
        || atomic_load_explicit(&_deckGen[deck], memory_order_acquire) != expectedGen) {
        return 0;
    }

    if (!_engine.isRunning
        && !atomic_load_explicit(&_userPaused, memory_order_acquire)
        && !atomic_load_explicit(&_osInterrupted, memory_order_acquire)) {
        [self ensureEngineRunning];
    }

    AVAudioPlayerNode *player = _players[(NSUInteger)deck];
    atomic_fetch_add_explicit(&_pendingBuffers[deck], 1, memory_order_acq_rel);
    atomic_fetch_add_explicit(&_queuedFrames[deck], (int64_t)frames, memory_order_acq_rel);

    __weak typeof(self) weakSelf = self;
    [player scheduleBuffer:buf
    completionCallbackType:AVAudioPlayerNodeCompletionDataPlayedBack
         completionHandler:^(AVAudioPlayerNodeCompletionCallbackType callbackType) {
        (void)callbackType;
        __strong typeof(weakSelf) strongSelf = weakSelf;
        if (!strongSelf) return;
        // First check atomic deck generation with ZERO locks: if deck was stopped/reset, bail immediately.
        if (atomic_load_explicit(&strongSelf->_deckGen[deck], memory_order_acquire) != expectedGen) {
            return;
        }
        int32_t prevBufs = atomic_fetch_sub_explicit(&strongSelf->_pendingBuffers[deck], 1, memory_order_acq_rel);
        if (prevBufs <= 1) {
            atomic_store_explicit(&strongSelf->_pendingBuffers[deck], 0, memory_order_release);
        }
        int64_t prevQ = atomic_fetch_sub_explicit(&strongSelf->_queuedFrames[deck], (int64_t)frames, memory_order_acq_rel);
        if (prevQ <= (int64_t)frames) {
            atomic_store_explicit(&strongSelf->_queuedFrames[deck], 0, memory_order_release);
        }
        atomic_fetch_add_explicit(&strongSelf->_playedFrames[deck], (int64_t)frames, memory_order_acq_rel);
    }];

    // Guard against ultra-rare concurrent stopDeck between re-check and scheduleBuffer
    if (atomic_load_explicit(&_deckGen[deck], memory_order_acquire) != expectedGen) {
        if (!atomic_load_explicit(&_deckActive[deck], memory_order_acquire)) {
            [player stop];
        }
        return 0;
    }

    if (!player.isPlaying
        && !atomic_load_explicit(&_userPaused, memory_order_acquire)
        && !atomic_load_explicit(&_osInterrupted, memory_order_acquire)
        && _engine.isRunning
        && atomic_load_explicit(&_deckGen[deck], memory_order_acquire) == expectedGen) {
        [player play];
    }
    return 1;
}

- (void)setVolume:(float)vol forDeck:(int)deck {
    if (deck < 0 || deck > 1) return;
    float clamped = vol < 0.0f ? 0.0f : (vol > 1.0f ? 1.0f : vol);
    atomic_store_explicit(&_deckVolume[deck], clamped, memory_order_release);
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)) {
        _players[(NSUInteger)deck].volume = clamped;
    }
}

- (void)setRate:(float)rate forDeck:(int)deck {
    float clamped = rate < 0.5f ? 0.5f : (rate > 2.0f ? 2.0f : rate);
    BOOL built = atomic_load_explicit(&_graphBuilt, memory_order_acquire);
    if (deck < 0) {
        for (int i = 0; i < 2; i++) {
            atomic_store_explicit(&_deckRate[i], clamped, memory_order_release);
            if (built) {
                _timePitches[(NSUInteger)i].rate = clamped;
                _timePitches[(NSUInteger)i].pitch = 0.0f;
            }
        }
    } else if (deck <= 1) {
        atomic_store_explicit(&_deckRate[deck], clamped, memory_order_release);
        if (built) {
            _timePitches[(NSUInteger)deck].rate = clamped;
            _timePitches[(NSUInteger)deck].pitch = 0.0f;
        }
    }
    if (built && _engine.isRunning && !atomic_load_explicit(&_userPaused, memory_order_acquire) && [self hasAnyActiveDeck]) {
        dispatch_async(dispatch_get_main_queue(), ^{
            gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(clamped);
            spotirust_ios_apply_now_playing_main();
        });
    }
}

- (void)setLowEq:(float)gainDb forDeck:(int)deck {
    if (deck < 0 || deck > 1) return;
    float clamped = gainDb < -24.0f ? -24.0f : (gainDb > 12.0f ? 12.0f : gainDb);
    atomic_store_explicit(&_deckLowEqDb[deck], clamped, memory_order_release);
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)) {
        _eqs[(NSUInteger)deck].bands[0].gain = clamped;
    }
}

- (void)setMidEq:(float)gainDb forDeck:(int)deck {
    if (deck < 0 || deck > 1) return;
    float clamped = gainDb < -24.0f ? -24.0f : (gainDb > 12.0f ? 12.0f : gainDb);
    atomic_store_explicit(&_deckMidEqDb[deck], clamped, memory_order_release);
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)) {
        _eqs[(NSUInteger)deck].bands[1].gain = clamped;
    }
}

- (void)pauseEngineByUser:(BOOL)byUser {
    if (byUser) {
        atomic_store_explicit(&_userPaused, YES, memory_order_release);
        atomic_store_explicit(&_osInterrupted, NO, memory_order_release);
    }
    BOOL hadActive = [self hasAnyActiveDeck];
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)) {
        for (int i = 0; i < 2; i++) {
            if (atomic_load_explicit(&_deckActive[i], memory_order_acquire) && _players[(NSUInteger)i].isPlaying) {
                [_players[(NSUInteger)i] pause];
            }
        }
    }

    if (hadActive || byUser) {
        dispatch_async(dispatch_get_main_queue(), ^{
            gSkipResolveInFlight = NO;
            gTrackConfirmedPlaying = NO;
            gLastKnownPlaying = NO;
            gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
            spotirust_ios_apply_now_playing_main();
        });
    }
}

- (void)resumeEngine {
    spotirust_activate_playback_session(YES);
    atomic_store_explicit(&_userPaused, NO, memory_order_release);
    atomic_store_explicit(&_osInterrupted, NO, memory_order_release);
    BOOL resumedAny = NO;
    int primary = atomic_load_explicit(&_primaryDeck, memory_order_acquire);
    if (primary < 0 || primary > 1) primary = 0;
    float activeRate = atomic_load_explicit(&_deckRate[primary], memory_order_acquire);
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire) && [self hasAnyActiveDeck]) {
        if ([self ensureEngineRunning]) {
            for (int i = 0; i < 2; i++) {
                if (atomic_load_explicit(&_deckActive[i], memory_order_acquire)) {
                    [_players[(NSUInteger)i] play];
                    resumedAny = YES;
                }
            }
        }
    }

    if (resumedAny) {
        dispatch_async(dispatch_get_main_queue(), ^{
            gTrackConfirmedPlaying = YES;
            gLastKnownPlaying = YES;
            gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(activeRate);
            spotirust_ios_enforce_remote_commands_main(NO);
            spotirust_ios_apply_now_playing_main();
        });
    }
}

- (void)stopDeck:(int)deck {
    if (deck < 0 || deck > 1) return;
    // Lock-free stop: increment generation and zero counters BEFORE [player stop]
    atomic_fetch_add_explicit(&_deckGen[deck], 1, memory_order_acq_rel);
    atomic_store_explicit(&_deckActive[deck], NO, memory_order_release);
    atomic_store_explicit(&_pendingBuffers[deck], 0, memory_order_release);
    atomic_store_explicit(&_queuedFrames[deck], 0, memory_order_release);
    atomic_store_explicit(&_playedFrames[deck], 0, memory_order_release);
    atomic_store_explicit(&_deckMidEqDb[deck], 0.0f, memory_order_release);
    if (![self hasAnyActiveDeck]) {
        atomic_store_explicit(&_shouldBeRunning, NO, memory_order_release);
    }
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)) {
        _eqs[(NSUInteger)deck].bands[1].gain = 0.0f;
        [_players[(NSUInteger)deck] stop];
    }
}

- (void)stopAllDecks {
    for (int i = 0; i < 2; i++) {
        atomic_fetch_add_explicit(&_deckGen[i], 1, memory_order_acq_rel);
        atomic_store_explicit(&_deckActive[i], NO, memory_order_release);
        atomic_store_explicit(&_pendingBuffers[i], 0, memory_order_release);
        atomic_store_explicit(&_queuedFrames[i], 0, memory_order_release);
        atomic_store_explicit(&_playedFrames[i], 0, memory_order_release);
        atomic_store_explicit(&_deckMidEqDb[i], 0.0f, memory_order_release);
    }
    atomic_store_explicit(&_shouldBeRunning, NO, memory_order_release);
    atomic_store_explicit(&_wasPlayingBeforeInterruption, NO, memory_order_release);
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)) {
        for (int i = 0; i < 2; i++) {
            _eqs[(NSUInteger)i].bands[1].gain = 0.0f;
            [_players[(NSUInteger)i] stop];
        }
    }
}

- (int64_t)queuedFramesForDeck:(int)deck {
    if (deck < 0 || deck > 1) return 0;
    if (!atomic_load_explicit(&_deckActive[deck], memory_order_acquire)) return 0;
    int64_t v = atomic_load_explicit(&_queuedFrames[deck], memory_order_acquire);
    return v > 0 ? v : 0;
}

- (int64_t)playedFramesForDeck:(int)deck {
    if (deck < 0 || deck > 1) return 0;
    if (!atomic_load_explicit(&_deckActive[deck], memory_order_acquire)) return 0;
    int64_t v = atomic_load_explicit(&_playedFrames[deck], memory_order_acquire);
    return v > 0 ? v : 0;
}

- (int32_t)pendingBuffersForDeck:(int)deck {
    if (deck < 0 || deck > 1) return 0;
    if (!atomic_load_explicit(&_deckActive[deck], memory_order_acquire)) return 0;
    int32_t v = atomic_load_explicit(&_pendingBuffers[deck], memory_order_acquire);
    return v > 0 ? v : 0;
}

- (void)handleInterruptionBegan {
    if ([self hasAnyActiveDeck]) {
        BOOL wasPlaying = (!atomic_load_explicit(&_userPaused, memory_order_acquire)
                           && atomic_load_explicit(&_shouldBeRunning, memory_order_acquire));
        atomic_store_explicit(&_wasPlayingBeforeInterruption, wasPlaying, memory_order_release);
        atomic_store_explicit(&_osInterrupted, YES, memory_order_release);
        if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)) {
            for (int i = 0; i < 2; i++) {
                if (atomic_load_explicit(&_deckActive[i], memory_order_acquire) && _players[(NSUInteger)i].isPlaying) {
                    [_players[(NSUInteger)i] pause];
                }
            }
        }
    }
}

- (BOOL)handleInterruptionEnded {
    atomic_store_explicit(&_osInterrupted, NO, memory_order_release);
    BOOL shouldResume = (!atomic_load_explicit(&_userPaused, memory_order_acquire)
                         && atomic_exchange_explicit(&_wasPlayingBeforeInterruption, NO, memory_order_acq_rel)
                         && [self hasAnyActiveDeck]);
    if (shouldResume) {
        [self resumeEngine];
    }
    return shouldResume;
}

- (void)handleRouteChange:(AVAudioSessionRouteChangeReason)reason {
    if (reason == AVAudioSessionRouteChangeReasonOldDeviceUnavailable) {
        if ([self hasAnyActiveDeck]) {
            [self pauseEngineByUser:YES];
        }
        return;
    }
    if (atomic_load_explicit(&_graphBuilt, memory_order_acquire)
        && atomic_load_explicit(&_shouldBeRunning, memory_order_acquire)
        && !atomic_load_explicit(&_userPaused, memory_order_acquire)
        && !atomic_load_explicit(&_osInterrupted, memory_order_acquire)
        && [self hasAnyActiveDeck]
        && !_engine.isRunning) {
        [self resumeEngine];
    }
}

- (uint64_t)beginSeekToSeconds:(double)targetSec {
    double safeTarget = (isfinite(targetSec) && targetSec >= 0.0) ? targetSec : 0.0;
    uint64_t nextSeekGen = atomic_fetch_add_explicit(&_seekGen, 1, memory_order_acq_rel) + 1;
    atomic_store_explicit(&_seekGuardUntil, CFAbsoluteTimeGetCurrent() + 1.5, memory_order_release);
    void (^applyOptimistic)(void) = ^{
        gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(safeTarget);
        spotirust_ios_apply_now_playing_main();
    };
    if ([NSThread isMainThread]) {
        applyOptimistic();
    } else {
        dispatch_async(dispatch_get_main_queue(), applyOptimistic);
    }
    return nextSeekGen;
}

- (void)updateActiveDeckMeta:(int)deck gen:(uint64_t)playGen trackId:(NSString *)trackId elapsed:(double)elapsedSec duration:(double)durationSec metaFlags:(int)metaFlags {
    if (deck < 0 || deck > 1) return;
    atomic_store_explicit(&_primaryDeck, deck, memory_order_release);
    float rate = atomic_load_explicit(&_deckRate[deck], memory_order_acquire);
    BOOL isPlayingNow = (!atomic_load_explicit(&_userPaused, memory_order_acquire)
                         && !atomic_load_explicit(&_osInterrupted, memory_order_acquire)
                         && atomic_load_explicit(&_deckActive[deck], memory_order_acquire));

    if (metaFlags == 1 || metaFlags == 2) {
        // Новый трек (кроссфейд) или завершение двухшагового seek — снимаем seek-guard
        atomic_store_explicit(&_seekGuardUntil, 0.0, memory_order_release);
    } else {
        // Обычный периодический тик: пока идёт фоновый seek, не откатываем Lock Screen к старому времени!
        double guardUntil = atomic_load_explicit(&_seekGuardUntil, memory_order_acquire);
        if (guardUntil > 0.0 && CFAbsoluteTimeGetCurrent() < guardUntil) {
            return;
        }
    }

    uint64_t capturedSeekGen = atomic_load_explicit(&_seekGen, memory_order_acquire);
    NSString *tidCopy = [trackId ?: @"" copy];
    dispatch_async(dispatch_get_main_queue(), ^{
        if (metaFlags == 0 && atomic_load_explicit(&self->_seekGen, memory_order_acquire) != capturedSeekGen) {
            return;
        }
        double safeEl = (isfinite(elapsedSec) && elapsedSec >= 0.0) ? elapsedSec : 0.0;
        if (metaFlags == 1) {
            if (playGen > 0) {
                gActiveMediaGen = playGen;
                gIgnoreMediaGen = 0;
            }
            if (tidCopy.length > 0) {
                gActiveTrackId = tidCopy;
            }
            if (gNextTrackInfo.count > 0 && [gNextTrackInfo[MPMediaItemPropertyTitle] length] > 0) {
                [gNowPlayingInfo addEntriesFromDictionary:gNextTrackInfo];
                if (gNextCoverURL.length > 8 && gNextArtworkImage) {
                    gNowPlayingCoverURL = [gNextCoverURL copy];
                    gNowPlayingArtworkImage = gNextArtworkImage;
                }
                [gNextTrackInfo removeAllObjects];
            }
            gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(safeEl);
            gTrackConfirmedPlaying = isPlayingNow;
            gLastKnownPlaying = isPlayingNow;
            gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = isPlayingNow ? @(rate) : @(0.0);
            if (isfinite(durationSec) && durationSec > 0.0) {
                gNowPlayingInfo[MPMediaItemPropertyPlaybackDuration] = @(durationSec);
            }
            spotirust_ios_apply_now_playing_main();
            return;
        }
        gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(safeEl);
        BOOL needApply = (metaFlags == 2);
        if (isfinite(durationSec) && durationSec > 0.0) {
            NSNumber *prevDur = gNowPlayingInfo[MPMediaItemPropertyPlaybackDuration];
            if (!prevDur || fabs(prevDur.doubleValue - durationSec) > 0.5) {
                gNowPlayingInfo[MPMediaItemPropertyPlaybackDuration] = @(durationSec);
                needApply = YES;
            }
        }
        if (needApply) {
            gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = isPlayingNow ? @(rate) : @(0.0);
            spotirust_ios_apply_now_playing_main();
        }
    });
}

@end

// MARK: - Native Hardware Gapless Audio Engine (`AVQueuePlayer` Fallback)

static void *kSpAVTimeControlCtx = &kSpAVTimeControlCtx;
static void *kSpAVCurrentItemCtx = &kSpAVCurrentItemCtx;
static void *kSpAVItemStatusCtx = &kSpAVItemStatusCtx;
static const void *kSpAVItemTrackIdKey = &kSpAVItemTrackIdKey;
static const void *kSpAVItemGenKey = &kSpAVItemGenKey;
static const void *kSpAVItemUrlKey = &kSpAVItemUrlKey;

static NSString *spotirust_sanitize_err_msg(NSString * _Nullable raw) {
    if (!raw || raw.length == 0) return @"AVPlayer error";
    NSString *s = [[raw stringByReplacingOccurrencesOfString:@"\r" withString:@" "]
        stringByReplacingOccurrencesOfString:@"\n" withString:@" "];
    if (s.length > 220) {
        s = [s substringToIndex:220];
    }
    return s;
}

@interface SpotiRustAVEngine : NSObject
@property (nonatomic, strong) AVQueuePlayer *player;
@property (nonatomic, strong, nullable) id timeObserver;
@property (nonatomic, strong, nullable) AVPlayerItem *observedItem;
@property (nonatomic, strong, nullable) AVPlayerItem *preloadedNextItem;
@property (nonatomic, copy, nullable) NSString *preloadedNextTrackId;
@property (nonatomic, copy, nullable) NSString *preloadedNextUrl;
@property (nonatomic, assign) uint64_t currentGen;
@property (nonatomic, copy, nullable) NSString *currentTrackId;
@property (nonatomic, assign) BOOL userPaused;
@property (nonatomic, assign) BOOL osInterrupted;
@property (nonatomic, assign) BOOL wasPlayingBeforeInterruption;
@property (nonatomic, assign) float targetRate;
+ (instancetype)shared;
- (void)playUrl:(NSString *)urlStr gen:(uint64_t)playGen trackId:(NSString *)trackId;
- (void)preloadNextUrl:(NSString * _Nullable)urlStr trackId:(NSString * _Nullable)trackId;
- (void)pausePlayback:(BOOL)byUser;
- (void)resumePlayback;
- (void)seekToSeconds:(double)seconds;
- (void)stopPlayback;
- (void)setPlaybackRate:(float)rate;
@end

@implementation SpotiRustAVEngine

+ (instancetype)shared {
    static SpotiRustAVEngine *sInstance = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        sInstance = [[SpotiRustAVEngine alloc] init];
    });
    return sInstance;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        _targetRate = 1.0f;
        _player = [[AVQueuePlayer alloc] init];
        _player.actionAtItemEnd = AVPlayerActionAtItemEndAdvance;
        _player.automaticallyWaitsToMinimizeStalling = YES;

        [_player addObserver:self
                  forKeyPath:@"timeControlStatus"
                     options:NSKeyValueObservingOptionNew
                     context:kSpAVTimeControlCtx];
        [_player addObserver:self
                  forKeyPath:@"currentItem"
                     options:NSKeyValueObservingOptionNew
                     context:kSpAVCurrentItemCtx];

        NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
        [nc addObserver:self
               selector:@selector(handleItemDidPlayToEnd:)
                   name:AVPlayerItemDidPlayToEndTimeNotification
                 object:nil];
        [nc addObserver:self
               selector:@selector(handleItemFailedToPlayToEnd:)
                   name:AVPlayerItemFailedToPlayToEndTimeNotification
                 object:nil];

        __weak typeof(self) weakSelf = self;
        CMTime interval = CMTimeMakeWithSeconds(0.5, NSEC_PER_SEC);
        _timeObserver = [_player addPeriodicTimeObserverForInterval:interval
                                                              queue:dispatch_get_main_queue()
                                                         usingBlock:^(CMTime time) {
            __strong typeof(weakSelf) strongSelf = weakSelf;
            if (!strongSelf) return;
            [strongSelf handlePeriodicTime:time];
        }];
    }
    return self;
}

- (void)detachObservedItem {
    if (self.observedItem) {
        @try {
            [self.observedItem removeObserver:self forKeyPath:@"status" context:kSpAVItemStatusCtx];
        } @catch (__unused NSException *ex) {}
        self.observedItem = nil;
    }
}

- (void)attachObservedItem:(AVPlayerItem * _Nullable)item {
    if (self.observedItem == item) return;
    [self detachObservedItem];
    if (item) {
        self.observedItem = item;
        [item addObserver:self
               forKeyPath:@"status"
                  options:NSKeyValueObservingOptionNew
                  context:kSpAVItemStatusCtx];
    }
}

- (AVPlayerItem * _Nullable)buildPlayerItemForUrl:(NSString *)urlStr trackId:(NSString *)trackId gen:(uint64_t)playGen {
    if (!urlStr || urlStr.length == 0) return nil;
    NSURL *u = [NSURL URLWithString:urlStr];
    if (!u) return nil;
    AVURLAsset *asset = [AVURLAsset URLAssetWithURL:u options:nil];
    AVPlayerItem *item = [AVPlayerItem playerItemWithAsset:asset];
    item.preferredForwardBufferDuration = 12.0;
    objc_setAssociatedObject(item, kSpAVItemTrackIdKey, [trackId ?: @"" copy], OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    objc_setAssociatedObject(item, kSpAVItemGenKey, @(playGen), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    objc_setAssociatedObject(item, kSpAVItemUrlKey, [urlStr copy], OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    return item;
}

- (void)handlePeriodicTime:(CMTime)time {
    AVPlayerItem *item = self.player.currentItem;
    if (!item || self.currentGen == 0) return;
    double curSec = CMTIME_IS_NUMERIC(time) ? CMTimeGetSeconds(time) : 0.0;
    if (!isfinite(curSec) || curSec < 0.0) curSec = 0.0;
    CMTime durT = item.duration;
    double durSec = CMTIME_IS_NUMERIC(durT) ? CMTimeGetSeconds(durT) : 0.0;
    if (!isfinite(durSec) || durSec < 0.0) durSec = 0.0;

    gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(curSec);
    if (durSec > 0.0) {
        NSNumber *prevDur = gNowPlayingInfo[MPMediaItemPropertyPlaybackDuration];
        gNowPlayingInfo[MPMediaItemPropertyPlaybackDuration] = @(durSec);
        if (!prevDur || prevDur.doubleValue <= 0.1) {
            spotirust_ios_apply_now_playing_main();
        }
    }
    NSString *ev = [NSString stringWithFormat:@"av_time:%llu:%.2f:%.2f",
                    (unsigned long long)self.currentGen, curSec, durSec];
    spotirust_enqueue_media_event_coalesced(@"av_time:", ev);
}

- (void)handleItemDidPlayToEnd:(NSNotification *)note {
    AVPlayerItem *endedItem = [note.object isKindOfClass:[AVPlayerItem class]] ? (AVPlayerItem *)note.object : nil;
    if (!endedItem) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        id genObj = objc_getAssociatedObject(endedItem, kSpAVItemGenKey);
        NSNumber *endedGenNum = [genObj isKindOfClass:[NSNumber class]] ? (NSNumber *)genObj : nil;
        if (!endedGenNum || endedGenNum.unsignedLongLongValue == 0 || endedGenNum.unsignedLongLongValue != self.currentGen) {
            return;
        }
        NSArray<AVPlayerItem *> *items = self.player.items;
        AVPlayerItem *nextItem = nil;
        if (self.preloadedNextItem && self.preloadedNextItem != endedItem && [items containsObject:self.preloadedNextItem]) {
            nextItem = self.preloadedNextItem;
        } else if (items.count > 1 && items[0] == endedItem) {
            nextItem = items[1];
        } else if (self.player.currentItem && self.player.currentItem != endedItem) {
            nextItem = self.player.currentItem;
        }

        if (nextItem) {
            // Аппаратный бесшовный переход (AVQueuePlayer AVPlayerActionAtItemEndAdvance)!
            uint64_t nextGen = self.currentGen + 1;
            self.currentGen = nextGen;
            gActiveMediaGen = nextGen;
            gIgnoreMediaGen = 0;

            id tidObj = objc_getAssociatedObject(nextItem, kSpAVItemTrackIdKey);
            NSString *assocTid = [tidObj isKindOfClass:[NSString class]] ? (NSString *)tidObj : nil;
            NSString *nextTid = (assocTid && assocTid.length > 0) ? assocTid : (self.preloadedNextTrackId ?: @"");
            self.currentTrackId = nextTid;
            gActiveTrackId = nextTid.length > 0 ? [nextTid copy] : nil;
            objc_setAssociatedObject(nextItem, kSpAVItemGenKey, @(nextGen), OBJC_ASSOCIATION_RETAIN_NONATOMIC);

            self.preloadedNextItem = nil;
            self.preloadedNextTrackId = nil;
            self.preloadedNextUrl = nil;
            [self attachObservedItem:nextItem];

            spotirust_ios_begin_bg_resolve_task_main();
            if (gNextTrackInfo.count > 0 && [gNextTrackInfo[MPMediaItemPropertyTitle] length] > 0) {
                [gNowPlayingInfo addEntriesFromDictionary:gNextTrackInfo];
                gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(0.0);
                if (gNextCoverURL.length > 8 && gNextArtworkImage) {
                    gNowPlayingCoverURL = [gNextCoverURL copy];
                    gNowPlayingArtworkImage = gNextArtworkImage;
                }
                [gNextTrackInfo removeAllObjects];
            }
            gTrackConfirmedPlaying = YES;
            gLastKnownPlaying = YES;
            gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(self.targetRate);
            spotirust_ios_apply_now_playing_main();

            NSString *ev = [NSString stringWithFormat:@"av_gapless:%llu:%@",
                            (unsigned long long)nextGen, nextTid ?: @""];
            spotirust_enqueue_media_event(ev);
        } else {
            spotirust_ios_begin_bg_resolve_task_main();
            NSString *ev = [NSString stringWithFormat:@"av_ended:%llu:%@",
                            (unsigned long long)self.currentGen, self.currentTrackId ?: @""];
            spotirust_enqueue_media_event(ev);
        }
    });
}

- (void)handleItemFailedToPlayToEnd:(NSNotification *)note {
    AVPlayerItem *failedItem = [note.object isKindOfClass:[AVPlayerItem class]] ? (AVPlayerItem *)note.object : nil;
    NSError *err = [note.userInfo[AVPlayerItemFailedToPlayToEndTimeErrorKey] isKindOfClass:[NSError class]]
        ? (NSError *)note.userInfo[AVPlayerItemFailedToPlayToEndTimeErrorKey]
        : nil;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (failedItem && self.observedItem && failedItem != self.observedItem) return;
        gTrackConfirmedPlaying = NO;
        gLastKnownPlaying = NO;
        NSString *desc = err ? [NSString stringWithFormat:@"%@ (code %ld)",
                                spotirust_sanitize_err_msg(err.localizedDescription),
                                (long)err.code]
                             : @"AVPlayerItem failed to play to end";
        NSLog(@"[AVQueue] FailedToPlayToEnd gen=%llu err=%@", (unsigned long long)self.currentGen, desc);
        NSString *ev = [NSString stringWithFormat:@"av_error:%llu:%@",
                        (unsigned long long)self.currentGen, desc];
        spotirust_enqueue_media_event(ev);
    });
}

- (void)observeValueForKeyPath:(NSString *)keyPath
                      ofObject:(id)object
                        change:(NSDictionary<NSKeyValueChangeKey, id> *)change
                       context:(void *)context {
    (void)change;
    if (context == kSpAVCurrentItemCtx) {
        dispatch_async(dispatch_get_main_queue(), ^{
            [self attachObservedItem:self.player.currentItem];
        });
        return;
    }
    if (context == kSpAVItemStatusCtx) {
        AVPlayerItem *item = [object isKindOfClass:[AVPlayerItem class]] ? (AVPlayerItem *)object : nil;
        dispatch_async(dispatch_get_main_queue(), ^{
            if (!item || item != self.observedItem) return;
            if (item.status == AVPlayerItemStatusFailed) {
                gTrackConfirmedPlaying = NO;
                gLastKnownPlaying = NO;
                NSError *err = item.error;
                NSString *desc = err ? [NSString stringWithFormat:@"%@ (code %ld)",
                                        spotirust_sanitize_err_msg(err.localizedDescription),
                                        (long)err.code]
                                     : @"AVPlayerItemStatusFailed";
                NSLog(@"[AVQueue] ItemStatusFailed gen=%llu err=%@", (unsigned long long)self.currentGen, desc);
                NSString *ev = [NSString stringWithFormat:@"av_error:%llu:%@",
                                (unsigned long long)self.currentGen, desc];
                spotirust_enqueue_media_event(ev);
            }
        });
        return;
    }
    if (context == kSpAVTimeControlCtx) {
        dispatch_async(dispatch_get_main_queue(), ^{
            AVPlayerTimeControlStatus st = self.player.timeControlStatus;
            uint64_t g = self.currentGen;
            if (g == 0) return;
            if (st == AVPlayerTimeControlStatusPlaying) {
                gTrackConfirmedPlaying = YES;
                gLastKnownPlaying = YES;
                gSkipResolveInFlight = NO;
                if (fabsf(self.player.rate - self.targetRate) > 0.01f && self.targetRate >= 0.5f) {
                    self.player.rate = self.targetRate;
                }
                gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(self.targetRate);
                spotirust_ios_enforce_remote_commands_main(NO);
                spotirust_ios_apply_now_playing_main();
                spotirust_ios_schedule_bg_task_grace_end_main();
                spotirust_enqueue_media_event([NSString stringWithFormat:@"av_status:%llu:playing", (unsigned long long)g]);
            } else if (st == AVPlayerTimeControlStatusWaitingToPlayAtSpecifiedRate) {
                gTrackConfirmedPlaying = NO;
                gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
                spotirust_ios_apply_now_playing_main();
                spotirust_enqueue_media_event([NSString stringWithFormat:@"av_status:%llu:waiting", (unsigned long long)g]);
            } else if (st == AVPlayerTimeControlStatusPaused) {
                gTrackConfirmedPlaying = NO;
                gLastKnownPlaying = NO;
                gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
                spotirust_ios_apply_now_playing_main();
                spotirust_enqueue_media_event([NSString stringWithFormat:@"av_status:%llu:paused:%d",
                                               (unsigned long long)g, self.userPaused ? 1 : 0]);
            }
        });
        return;
    }
    [super observeValueForKeyPath:keyPath ofObject:object change:change context:context];
}

- (void)playUrl:(NSString *)urlStr gen:(uint64_t)playGen trackId:(NSString *)trackId {
    if (!urlStr || urlStr.length == 0) return;
    [[SpotiRustDualDeckEngine shared] stopAllDecks];
    spotirust_activate_playback_session(YES);
    spotirust_drop_queued_media_events(@[@"os_pause", @"pause"]);

    self.userPaused = NO;
    self.osInterrupted = NO;
    self.wasPlayingBeforeInterruption = NO;
    self.currentGen = playGen;
    self.currentTrackId = trackId ?: @"";
    gActiveMediaGen = playGen;
    gIgnoreMediaGen = 0;
    gActiveTrackId = (trackId && trackId.length > 0) ? [trackId copy] : nil;
    gTrackConfirmedPlaying = NO;
    gLastKnownPlaying = NO;

    self.preloadedNextItem = nil;
    self.preloadedNextTrackId = nil;
    self.preloadedNextUrl = nil;
    [self detachObservedItem];
    [self.player removeAllItems];

    AVPlayerItem *item = [self buildPlayerItemForUrl:urlStr trackId:self.currentTrackId gen:playGen];
    if (!item) {
        spotirust_enqueue_media_event([NSString stringWithFormat:@"av_error:%llu:Invalid audio URL",
                                       (unsigned long long)playGen]);
        return;
    }
    [self attachObservedItem:item];
    [self.player insertItem:item afterItem:nil];
    [self.player play];
    if (fabsf(self.targetRate - 1.0f) > 0.01f && self.targetRate >= 0.5f) {
        self.player.rate = self.targetRate;
    }
}

- (void)preloadNextUrl:(NSString * _Nullable)urlStr trackId:(NSString * _Nullable)trackId {
    if (!urlStr || urlStr.length == 0) {
        if (self.preloadedNextItem) {
            [self.player removeItem:self.preloadedNextItem];
        }
        self.preloadedNextItem = nil;
        self.preloadedNextTrackId = nil;
        self.preloadedNextUrl = nil;
        return;
    }
    AVPlayerItem *curItem = self.player.currentItem;
    if (!curItem) {
        return;
    }
    NSString *tid = trackId ?: @"";
    if (self.preloadedNextItem
        && [self.player.items containsObject:self.preloadedNextItem]
        && [self.preloadedNextTrackId isEqualToString:tid]
        && [self.preloadedNextUrl isEqualToString:urlStr]) {
        return;
    }
    // Удаляем все устаревшие элементы очереди после текущего currentItem
    NSArray<AVPlayerItem *> *existing = [self.player.items copy];
    for (AVPlayerItem *it in existing) {
        if (it != curItem) {
            [self.player removeItem:it];
        }
    }
    self.preloadedNextItem = nil;
    self.preloadedNextTrackId = nil;
    self.preloadedNextUrl = nil;

    AVPlayerItem *nextItem = [self buildPlayerItemForUrl:urlStr trackId:tid gen:0];
    if (!nextItem) return;
    if ([self.player canInsertItem:nextItem afterItem:curItem]) {
        [self.player insertItem:nextItem afterItem:curItem];
        self.preloadedNextItem = nextItem;
        self.preloadedNextTrackId = tid;
        self.preloadedNextUrl = urlStr;
        NSLog(@"[AVQueue] preloaded next item track=%@ (hardware gapless ready)", tid);
    }
}

- (void)pausePlayback:(BOOL)byUser {
    if (byUser) {
        self.userPaused = YES;
        self.osInterrupted = NO;
    }
    gSkipResolveInFlight = NO;
    [self.player pause];
    gTrackConfirmedPlaying = NO;
    gLastKnownPlaying = NO;
    gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
    spotirust_ios_apply_now_playing_main();
}

- (void)resumePlayback {
    spotirust_activate_playback_session(YES);
    self.userPaused = NO;
    self.osInterrupted = NO;
    if (!self.player.currentItem) {
        return;
    }
    [self.player play];
    if (fabsf(self.targetRate - 1.0f) > 0.01f && self.targetRate >= 0.5f) {
        self.player.rate = self.targetRate;
    }
}

- (void)seekToSeconds:(double)seconds {
    if (!self.player.currentItem || !isfinite(seconds)) return;
    double safeSec = seconds < 0.0 ? 0.0 : seconds;
    CMTime target = CMTimeMakeWithSeconds(safeSec, 600);
    [self.player seekToTime:target toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero completionHandler:^(BOOL finished) {
        (void)finished;
        dispatch_async(dispatch_get_main_queue(), ^{
            gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(safeSec);
            spotirust_ios_apply_now_playing_main();
        });
    }];
}

- (void)stopPlayback {
    self.userPaused = YES;
    self.osInterrupted = NO;
    self.wasPlayingBeforeInterruption = NO;
    gSkipResolveInFlight = NO;
    gTrackConfirmedPlaying = NO;
    gLastKnownPlaying = NO;
    self.preloadedNextItem = nil;
    self.preloadedNextTrackId = nil;
    self.preloadedNextUrl = nil;
    [self detachObservedItem];
    [self.player pause];
    [self.player removeAllItems];
    gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
    spotirust_ios_apply_now_playing_main();
}

- (void)setPlaybackRate:(float)rate {
    float clamped = rate < 0.5f ? 0.5f : (rate > 2.0f ? 2.0f : rate);
    self.targetRate = clamped;
    if (self.player.timeControlStatus == AVPlayerTimeControlStatusPlaying) {
        self.player.rate = clamped;
        gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(clamped);
        spotirust_ios_apply_now_playing_main();
    }
}

@end

void spotirust_av_play(const char * _Nullable url_utf8, uint64_t play_gen, const char * _Nullable track_id_utf8) {
    NSString *urlStr = url_utf8 ? [NSString stringWithUTF8String:url_utf8] : @"";
    NSString *tidStr = track_id_utf8 ? [NSString stringWithUTF8String:track_id_utf8] : @"";
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustAVEngine shared] playUrl:urlStr gen:play_gen trackId:tidStr];
    });
}

void spotirust_av_preload_next(const char * _Nullable url_utf8, const char * _Nullable track_id_utf8) {
    NSString *urlStr = url_utf8 ? [NSString stringWithUTF8String:url_utf8] : @"";
    NSString *tidStr = track_id_utf8 ? [NSString stringWithUTF8String:track_id_utf8] : @"";
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustAVEngine shared] preloadNextUrl:urlStr trackId:tidStr];
    });
}

void spotirust_av_pause(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustAVEngine shared] pausePlayback:YES];
    });
}

void spotirust_av_resume(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustAVEngine shared] resumePlayback];
    });
}

void spotirust_av_seek(double seconds) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustAVEngine shared] seekToSeconds:seconds];
    });
}

void spotirust_av_stop(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustDualDeckEngine shared] stopAllDecks];
        [[SpotiRustAVEngine shared] stopPlayback];
    });
}

void spotirust_av_set_rate(double rate) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustAVEngine shared] setPlaybackRate:(float)rate];
    });
}

void spotirust_engine_start_deck(int deck, double sample_rate, int channels, uint64_t play_gen, const char * _Nullable track_id_utf8) {
    NSString *tidStr = track_id_utf8 ? [NSString stringWithUTF8String:track_id_utf8] : @"";
    dispatch_async(dispatch_get_main_queue(), ^{
        SpotiRustAVEngine *av = [SpotiRustAVEngine shared];
        if (av.player.currentItem != nil) {
            [av stopPlayback];
        }
    });
    [[SpotiRustDualDeckEngine shared] startDeck:deck sampleRate:sample_rate channels:channels gen:play_gen trackId:tidStr];
}

int spotirust_engine_push_pcm(int deck, const float * _Nullable ptr, uint32_t frames) {
    return [[SpotiRustDualDeckEngine shared] pushPcmToDeck:deck samples:ptr frames:frames];
}

void spotirust_engine_set_volume(int deck, float vol) {
    [[SpotiRustDualDeckEngine shared] setVolume:vol forDeck:deck];
}

void spotirust_engine_set_rate(int deck, float rate) {
    [[SpotiRustDualDeckEngine shared] setRate:rate forDeck:deck];
}

void spotirust_engine_set_low_eq(int deck, float gain_db) {
    [[SpotiRustDualDeckEngine shared] setLowEq:gain_db forDeck:deck];
}

void spotirust_engine_set_mid_eq(int deck, float gain_db) {
    [[SpotiRustDualDeckEngine shared] setMidEq:gain_db forDeck:deck];
}

void spotirust_engine_pause(void) {
    [[SpotiRustDualDeckEngine shared] pauseEngineByUser:YES];
}

void spotirust_engine_resume(void) {
    [[SpotiRustDualDeckEngine shared] resumeEngine];
}

void spotirust_engine_stop_deck(int deck) {
    [[SpotiRustDualDeckEngine shared] stopDeck:deck];
}

int64_t spotirust_engine_queued_frames(int deck) {
    return [[SpotiRustDualDeckEngine shared] queuedFramesForDeck:deck];
}

int64_t spotirust_engine_played_frames(int deck) {
    return [[SpotiRustDualDeckEngine shared] playedFramesForDeck:deck];
}

uint64_t spotirust_engine_begin_seek(double target_sec) {
    return [[SpotiRustDualDeckEngine shared] beginSeekToSeconds:target_sec];
}

void spotirust_engine_set_active_deck_meta(int deck, uint64_t play_gen, const char * _Nullable track_id_utf8, double elapsed_sec, double duration_sec, int meta_flags) {
    NSString *tidStr = track_id_utf8 ? [NSString stringWithUTF8String:track_id_utf8] : @"";
    [[SpotiRustDualDeckEngine shared] updateActiveDeckMeta:deck gen:play_gen trackId:tidStr elapsed:elapsed_sec duration:duration_sec metaFlags:meta_flags];
}

static void spotirust_ios_end_bg_resolve_task_main(void) {
    if (gBgResolveTaskActive) {
        UIBackgroundTaskIdentifier tid = gBgResolveTaskId;
        gBgResolveTaskActive = NO;
        gBgResolveTaskId = UIBackgroundTaskInvalid;
        if (tid != UIBackgroundTaskInvalid) {
            [[UIApplication sharedApplication] endBackgroundTask:tid];
        }
    }
}

static void spotirust_ios_schedule_bg_task_grace_end_main(void) {
    if (!gBgResolveTaskActive) return;
    uint64_t myGen = gBgResolveTaskGen;
    // Держим фоновую задачу ещё 5с после старта реального трека, чтобы 2-секундная
    // фоновая предзагрузка следующего трека в Rust гарантированно успела завершиться при заблокированном экране!
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(5 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        if (gBgResolveTaskGen == myGen && !gSkipResolveInFlight) {
            spotirust_ios_end_bg_resolve_task_main();
        }
    });
}

static void spotirust_ios_begin_bg_resolve_task_main(void) {
    UIBackgroundTaskIdentifier prevTid = gBgResolveTaskActive ? gBgResolveTaskId : UIBackgroundTaskInvalid;
    uint64_t myGen = ++gBgResolveTaskGen;
    UIApplication *app = [UIApplication sharedApplication];
    UIBackgroundTaskIdentifier tid = [app beginBackgroundTaskWithName:@"SpotiRustBgResolve"
                                                    expirationHandler:^{
        dispatch_async(dispatch_get_main_queue(), ^{
            if (gBgResolveTaskGen == myGen) {
                spotirust_ios_end_bg_resolve_task_main();
            }
        });
    }];
    if (tid != UIBackgroundTaskInvalid) {
        gBgResolveTaskId = tid;
        gBgResolveTaskActive = YES;
        // Закрываем предыдущую задачу ТОЛЬКО после открытия новой, чтобы активный счётчик не падал в 0.
        if (prevTid != UIBackgroundTaskInvalid && prevTid != tid) {
            [app endBackgroundTask:prevTid];
        }
        // Автоматически закрываем фоновую задачу по страховочному таймауту 25с, чтобы iOS не ругался
        // и успевал завершиться 15с resolve + буферизация + 2с preload.
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(25 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
            if (gBgResolveTaskGen == myGen) {
                gSkipResolveInFlight = NO;
                spotirust_ios_end_bg_resolve_task_main();
            }
        });
    } else if (prevTid != UIBackgroundTaskInvalid) {
        gBgResolveTaskActive = NO;
        gBgResolveTaskId = UIBackgroundTaskInvalid;
        [app endBackgroundTask:prevTid];
    }
}

void spotirust_ios_begin_bg_resolve_task(void) {
    if ([NSThread isMainThread]) {
        spotirust_ios_begin_bg_resolve_task_main();
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            spotirust_ios_begin_bg_resolve_task_main();
        });
    }
}

void spotirust_ios_end_bg_resolve_task(void) {
    if ([NSThread isMainThread]) {
        spotirust_ios_end_bg_resolve_task_main();
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            spotirust_ios_end_bg_resolve_task_main();
        });
    }
}

static UIColor *spotirust_bg_color(void) {
    return [UIColor colorWithRed:0.0706 green:0.0706 blue:0.0706 alpha:1.0]; // #121212
}

// Красим ТОЛЬКО UIWindow.backgroundColor (один раз при старте) — НИКОГДА не трогаем
// rootViewController.view (TaoUIView0), потому что его drawRect:/layoutSubviews шлют
// события в tao AppState и паникуют/ломают цикл, если сработают в состоянии Waiting!
static void spotirust_apply_window_bg_once(void) {
    static BOOL applied = NO;
    if (applied) return;
    UIColor *bg = spotirust_bg_color();
    NSSet<UIScene *> *scenes = UIApplication.sharedApplication.connectedScenes;
    for (UIScene *scene in scenes) {
        if (![scene isKindOfClass:[UIWindowScene class]]) continue;
        UIWindowScene *ws = (UIWindowScene *)scene;
        for (UIWindow *w in ws.windows) {
            w.backgroundColor = bg;
            applied = YES;
        }
    }
}

static void spotirust_media_init_globals(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        gMediaLock = [[NSLock alloc] init];
        gMediaEventQueue = [NSMutableArray array];
        gNowPlayingInfo = [NSMutableDictionary dictionary];
        gNextTrackInfo = [NSMutableDictionary dictionary];
        gPrevTrackInfo = [NSMutableDictionary dictionary];
        gRemoteCommandTokens = [NSMutableArray array];
    });
}

static void spotirust_enqueue_media_event(NSString *ev) {
    if (!ev || ev.length == 0) return;
    spotirust_media_init_globals();
    [gMediaLock lock];
    if (gMediaEventQueue.count < 64) {
        [gMediaEventQueue addObject:[ev copy]];
    }
    [gMediaLock unlock];
}

static void spotirust_enqueue_media_event_coalesced(NSString *prefix, NSString *ev) {
    if (!ev || ev.length == 0 || !prefix || prefix.length == 0) return;
    spotirust_media_init_globals();
    [gMediaLock lock];
    for (NSInteger i = (NSInteger)gMediaEventQueue.count - 1; i >= 0; i--) {
        if ([gMediaEventQueue[(NSUInteger)i] hasPrefix:prefix]) {
            [gMediaEventQueue removeObjectAtIndex:(NSUInteger)i];
        }
    }
    if (gMediaEventQueue.count < 64) {
        [gMediaEventQueue addObject:[ev copy]];
    }
    [gMediaLock unlock];
}

static void spotirust_drop_queued_media_events(NSArray<NSString *> *types) {
    if (!types || types.count == 0) return;
    spotirust_media_init_globals();
    [gMediaLock lock];
    for (NSInteger i = (NSInteger)gMediaEventQueue.count - 1; i >= 0; i--) {
        NSString *ev = gMediaEventQueue[(NSUInteger)i];
        if ([types containsObject:ev]) {
            [gMediaEventQueue removeObjectAtIndex:(NSUInteger)i];
        }
    }
    [gMediaLock unlock];
}

static void spotirust_ios_enforce_remote_commands_main(BOOL forceRebind) {
    spotirust_media_init_globals();
    MPRemoteCommandCenter *rcc = [MPRemoteCommandCenter sharedCommandCenter];

    // 1. UNCONDITIONALLY disable all skip/seek commands (±10s / ±15s / << / >>) on every call
    //    so Lock Screen & Control Center ALWAYS display |< (previousTrack) and >| (nextTrack)
    //    even after WKWebView attaches its default HTML5 <audio> remote command handlers.
    [rcc.skipBackwardCommand removeTarget:nil];
    rcc.skipBackwardCommand.preferredIntervals = @[];
    rcc.skipBackwardCommand.enabled = NO;
    [rcc.skipForwardCommand removeTarget:nil];
    rcc.skipForwardCommand.preferredIntervals = @[];
    rcc.skipForwardCommand.enabled = NO;
    [rcc.seekBackwardCommand removeTarget:nil];
    rcc.seekBackwardCommand.enabled = NO;
    [rcc.seekForwardCommand removeTarget:nil];
    rcc.seekForwardCommand.enabled = NO;

    // 2. Bind play/pause/toggle/next/prev/seek handlers ONCE at init (or explicit forceRebind).
    //    NEVER tear down primary command targets on track switch — removing targets causes
    //    iOS SpringBoard to drop Dynamic Island!
    if (!gRemoteCommandsBound || forceRebind) {
        [gRemoteCommandTokens removeAllObjects];

        [rcc.previousTrackCommand removeTarget:nil];
        rcc.previousTrackCommand.enabled = YES;
        [gRemoteCommandTokens addObject:[rcc.previousTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event;
            // Сразу отсекаем запоздалые события старого трека (gIgnoreMediaGen), держим SpotiRustBgResolve
            // и обновляем метаданные нового трека с rate=0.0 (до реального старта и роста currentTime на d0).
            void (^onMain)(void) = ^{
                gIgnoreMediaGen = gActiveMediaGen;
                gTrackConfirmedPlaying = NO;
                gLastKnownPlaying = NO;
                gSkipResolveInFlight = YES;
                spotirust_ios_begin_bg_resolve_task_main();
                spotirust_activate_playback_session(YES);
                if (gPrevTrackInfo.count > 0 && [gPrevTrackInfo[MPMediaItemPropertyTitle] length] > 0) {
                    [gNowPlayingInfo addEntriesFromDictionary:gPrevTrackInfo];
                    gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(0.0);
                    if (gPrevCoverURL.length > 8 && gPrevArtworkImage) {
                        gNowPlayingCoverURL = [gPrevCoverURL copy];
                        gNowPlayingArtworkImage = gPrevArtworkImage;
                    }
                    [gPrevTrackInfo removeAllObjects];
                }
                gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
                gNowPlayingInfo[MPNowPlayingInfoPropertyDefaultPlaybackRate] = @(1.0);
                spotirust_ios_apply_now_playing_main();
            };
            if ([NSThread isMainThread]) {
                onMain();
            } else {
                dispatch_async(dispatch_get_main_queue(), onMain);
            }
            spotirust_enqueue_media_event(@"prev");
            return MPRemoteCommandHandlerStatusSuccess;
        }]];

        [rcc.nextTrackCommand removeTarget:nil];
        rcc.nextTrackCommand.enabled = YES;
        [gRemoteCommandTokens addObject:[rcc.nextTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event;
            void (^onMain)(void) = ^{
                gIgnoreMediaGen = gActiveMediaGen;
                gTrackConfirmedPlaying = NO;
                gLastKnownPlaying = NO;
                gSkipResolveInFlight = YES;
                spotirust_ios_begin_bg_resolve_task_main();
                spotirust_activate_playback_session(YES);
                if (gNextTrackInfo.count > 0 && [gNextTrackInfo[MPMediaItemPropertyTitle] length] > 0) {
                    [gNowPlayingInfo addEntriesFromDictionary:gNextTrackInfo];
                    gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(0.0);
                    if (gNextCoverURL.length > 8 && gNextArtworkImage) {
                        gNowPlayingCoverURL = [gNextCoverURL copy];
                        gNowPlayingArtworkImage = gNextArtworkImage;
                    }
                    [gNextTrackInfo removeAllObjects];
                }
                gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
                gNowPlayingInfo[MPNowPlayingInfoPropertyDefaultPlaybackRate] = @(1.0);
                spotirust_ios_apply_now_playing_main();
            };
            if ([NSThread isMainThread]) {
                onMain();
            } else {
                dispatch_async(dispatch_get_main_queue(), onMain);
            }
            spotirust_enqueue_media_event(@"next");
            return MPRemoteCommandHandlerStatusSuccess;
        }]];

        [rcc.playCommand removeTarget:nil];
        rcc.playCommand.enabled = YES;
        [gRemoteCommandTokens addObject:[rcc.playCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event;
            if ([[SpotiRustDualDeckEngine shared] hasAnyActiveDeck]) {
                [[SpotiRustDualDeckEngine shared] resumeEngine];
            } else {
                dispatch_async(dispatch_get_main_queue(), ^{
                    [[SpotiRustAVEngine shared] resumePlayback];
                });
            }
            spotirust_enqueue_media_event(@"play");
            return MPRemoteCommandHandlerStatusSuccess;
        }]];

        [rcc.pauseCommand removeTarget:nil];
        rcc.pauseCommand.enabled = YES;
        [gRemoteCommandTokens addObject:[rcc.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event;
            if ([[SpotiRustDualDeckEngine shared] hasAnyActiveDeck]) {
                [[SpotiRustDualDeckEngine shared] pauseEngineByUser:YES];
            } else {
                dispatch_async(dispatch_get_main_queue(), ^{
                    [[SpotiRustAVEngine shared] pausePlayback:YES];
                });
            }
            spotirust_enqueue_media_event(@"pause");
            return MPRemoteCommandHandlerStatusSuccess;
        }]];

        [rcc.togglePlayPauseCommand removeTarget:nil];
        rcc.togglePlayPauseCommand.enabled = YES;
        [gRemoteCommandTokens addObject:[rcc.togglePlayPauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event;
            spotirust_enqueue_media_event(@"toggle");
            return MPRemoteCommandHandlerStatusSuccess;
        }]];

        [rcc.changePlaybackPositionCommand removeTarget:nil];
        rcc.changePlaybackPositionCommand.enabled = YES;
        [gRemoteCommandTokens addObject:[rcc.changePlaybackPositionCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            if ([event isKindOfClass:[MPChangePlaybackPositionCommandEvent class]]) {
                MPChangePlaybackPositionCommandEvent *posEv = (MPChangePlaybackPositionCommandEvent *)event;
                double targetPos = posEv.positionTime;
                // Оптимистично фиксируем позицию на экране блокировки и блокируем устаревшие тики от старого seek_gen
                [[SpotiRustDualDeckEngine shared] beginSeekToSeconds:targetPos];
                if (![[SpotiRustDualDeckEngine shared] hasAnyActiveDeck]) {
                    dispatch_async(dispatch_get_main_queue(), ^{
                        [[SpotiRustAVEngine shared] seekToSeconds:targetPos];
                    });
                }
                spotirust_enqueue_media_event([NSString stringWithFormat:@"seek:%.2f", targetPos]);
            }
            return MPRemoteCommandHandlerStatusSuccess;
        }]];

        gRemoteCommandsBound = YES;
        [[UIApplication sharedApplication] beginReceivingRemoteControlEvents];
    } else {
        rcc.previousTrackCommand.enabled = YES;
        rcc.nextTrackCommand.enabled = YES;
        rcc.playCommand.enabled = YES;
        rcc.pauseCommand.enabled = YES;
        rcc.togglePlayPauseCommand.enabled = YES;
        rcc.changePlaybackPositionCommand.enabled = YES;
    }
}

static void spotirust_ios_apply_now_playing_main(void) {
    spotirust_media_init_globals();
    MPNowPlayingInfoCenter *center = [MPNowPlayingInfoCenter defaultCenter];
    // Никогда не перезаписываем nowPlayingInfo пустым словарём — обновляем существующий!
    NSMutableDictionary<NSString *, id> *info = [NSMutableDictionary dictionaryWithDictionary:(center.nowPlayingInfo ?: @{})];
    [info addEntriesFromDictionary:gNowPlayingInfo];
    NSString *title = info[MPMediaItemPropertyTitle];
    if (!title || title.length == 0) {
        return;
    }
    info[MPNowPlayingInfoPropertyMediaType] = @(MPNowPlayingInfoMediaTypeAudio);
    info[MPNowPlayingInfoPropertyIsLiveStream] = @(NO);
    info[MPNowPlayingInfoPropertyDefaultPlaybackRate] = @(1.0);

    NSNumber *rateNum = info[MPNowPlayingInfoPropertyPlaybackRate];
    BOOL playingNow = (gTrackConfirmedPlaying && rateNum != nil && rateNum.doubleValue > 0.01);
    info[MPNowPlayingInfoPropertyPlaybackRate] = playingNow ? rateNum : @(0.0);
    center.nowPlayingInfo = [info copy];
    if (@available(iOS 13.0, *)) {
        center.playbackState = playingNow ? MPNowPlayingPlaybackStatePlaying : MPNowPlayingPlaybackStatePaused;
    }
}

void spotirust_ios_media_init(void) {
    spotirust_media_init_globals();
    dispatch_async(dispatch_get_main_queue(), ^{
        spotirust_activate_playback_session(YES);
        [[UIApplication sharedApplication] beginReceivingRemoteControlEvents];
        spotirust_ios_enforce_remote_commands_main(YES);
    });
}

void spotirust_ios_media_set_upcoming_metadata(
    int is_next,
    const char * _Nullable title_utf8,
    const char * _Nullable artist_utf8,
    const char * _Nullable album_utf8,
    const char * _Nullable cover_url_utf8,
    double duration_sec
) {
    spotirust_media_init_globals();
    NSString *title = title_utf8 ? [NSString stringWithUTF8String:title_utf8] : @"";
    NSString *artist = artist_utf8 ? [NSString stringWithUTF8String:artist_utf8] : @"";
    NSString *album = album_utf8 ? [NSString stringWithUTF8String:album_utf8] : @"";
    NSString *coverUrl = cover_url_utf8 ? [NSString stringWithUTF8String:cover_url_utf8] : @"";

    dispatch_async(dispatch_get_main_queue(), ^{
        NSMutableDictionary<NSString *, id> *dict = is_next ? gNextTrackInfo : gPrevTrackInfo;
        [dict removeAllObjects];
        if (title.length == 0) {
            if (is_next) {
                gNextCoverURL = nil;
                gNextArtworkImage = nil;
            } else {
                gPrevCoverURL = nil;
                gPrevArtworkImage = nil;
            }
            return;
        }
        dict[MPMediaItemPropertyTitle] = title;
        if (artist.length > 0) dict[MPMediaItemPropertyArtist] = artist;
        if (album.length > 0) dict[MPMediaItemPropertyAlbumTitle] = album;
        if (duration_sec > 0.0) dict[MPMediaItemPropertyPlaybackDuration] = @(duration_sec);
        dict[MPNowPlayingInfoPropertyDefaultPlaybackRate] = @(1.0);
        dict[MPNowPlayingInfoPropertyMediaType] = @(MPNowPlayingInfoMediaTypeAudio);
        dict[MPNowPlayingInfoPropertyIsLiveStream] = @(NO);

        NSString *existingCover = is_next ? gNextCoverURL : gPrevCoverURL;
        UIImage *existingImg = is_next ? gNextArtworkImage : gPrevArtworkImage;
        if (coverUrl.length > 8 && [coverUrl isEqualToString:existingCover] && existingImg) {
            dict[MPMediaItemPropertyArtwork] = [[MPMediaItemArtwork alloc]
                initWithBoundsSize:existingImg.size
                    requestHandler:^UIImage * _Nonnull(CGSize size) {
                        (void)size;
                        return existingImg;
                    }];
            return;
        }

        if (coverUrl.length > 8 && ([coverUrl hasPrefix:@"https://"] || [coverUrl hasPrefix:@"http://"])) {
            if (is_next) {
                gNextCoverURL = [coverUrl copy];
                gNextArtworkImage = nil;
            } else {
                gPrevCoverURL = [coverUrl copy];
                gPrevArtworkImage = nil;
            }
            NSURL *u = [NSURL URLWithString:coverUrl];
            if (u) {
                [[[NSURLSession sharedSession] dataTaskWithURL:u completionHandler:^(NSData *data, NSURLResponse *resp, NSError *err) {
                    (void)resp;
                    if (err || data.length < 256) return;
                    UIImage *img = [UIImage imageWithData:data];
                    if (!img) return;
                    dispatch_async(dispatch_get_main_queue(), ^{
                        NSString *curUrl = is_next ? gNextCoverURL : gPrevCoverURL;
                        if (![curUrl isEqualToString:coverUrl]) return;
                        if (is_next) {
                            gNextArtworkImage = img;
                        } else {
                            gPrevArtworkImage = img;
                        }
                        NSMutableDictionary<NSString *, id> *targetDict = is_next ? gNextTrackInfo : gPrevTrackInfo;
                        targetDict[MPMediaItemPropertyArtwork] = [[MPMediaItemArtwork alloc]
                            initWithBoundsSize:img.size
                                requestHandler:^UIImage * _Nonnull(CGSize size) {
                                    (void)size;
                                    return img;
                                }];
                    });
                }] resume];
            }
        }
    });
}

void spotirust_ios_media_set_track_metadata(
    uint64_t gen,
    const char * _Nullable track_id_utf8,
    const char * _Nullable title_utf8,
    const char * _Nullable artist_utf8,
    const char * _Nullable album_utf8,
    const char * _Nullable cover_url_utf8,
    double duration_sec
) {
    spotirust_media_init_globals();
    NSString *trackId = track_id_utf8 ? [NSString stringWithUTF8String:track_id_utf8] : @"";
    NSString *title = title_utf8 ? [NSString stringWithUTF8String:title_utf8] : @"";
    NSString *artist = artist_utf8 ? [NSString stringWithUTF8String:artist_utf8] : @"";
    NSString *album = album_utf8 ? [NSString stringWithUTF8String:album_utf8] : @"";
    NSString *coverUrl = cover_url_utf8 ? [NSString stringWithUTF8String:cover_url_utf8] : @"";

    dispatch_async(dispatch_get_main_queue(), ^{
        if (gen > 0) {
            if (gen < gActiveMediaGen || (gIgnoreMediaGen > 0 && gen <= gIgnoreMediaGen)) {
                return;
            }
            if (gen > gActiveMediaGen) {
                gActiveMediaGen = gen;
                gIgnoreMediaGen = 0;
                gTrackConfirmedPlaying = NO;
                gLastKnownPlaying = NO;
                spotirust_drop_queued_media_events(@[@"os_pause", @"pause"]);
                gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
                gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(0.0);
            }
        } else if (gActiveMediaGen > 0 && trackId.length > 0 && gActiveTrackId.length > 0 && ![gActiveTrackId isEqualToString:trackId]) {
            return;
        }

        if (trackId.length > 0) {
            if (gen == 0 && gActiveTrackId.length > 0 && ![gActiveTrackId isEqualToString:trackId]) {
                return;
            }
            gActiveTrackId = [trackId copy];
        }

        BOOL titleChanged = (title.length > 0 && ![title isEqualToString:gNowPlayingInfo[MPMediaItemPropertyTitle]]);
        if (title.length > 0) gNowPlayingInfo[MPMediaItemPropertyTitle] = title;
        if (artist.length > 0) gNowPlayingInfo[MPMediaItemPropertyArtist] = artist;
        else [gNowPlayingInfo removeObjectForKey:MPMediaItemPropertyArtist];
        if (album.length > 0) gNowPlayingInfo[MPMediaItemPropertyAlbumTitle] = album;
        else [gNowPlayingInfo removeObjectForKey:MPMediaItemPropertyAlbumTitle];
        if (duration_sec > 0.0) gNowPlayingInfo[MPMediaItemPropertyPlaybackDuration] = @(duration_sec);
        if (titleChanged) {
            gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(0.0);
            if (!gTrackConfirmedPlaying) {
                gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
            }
        }
        gNowPlayingInfo[MPNowPlayingInfoPropertyDefaultPlaybackRate] = @(1.0);
        gNowPlayingInfo[MPNowPlayingInfoPropertyMediaType] = @(MPNowPlayingInfoMediaTypeAudio);
        gNowPlayingInfo[MPNowPlayingInfoPropertyIsLiveStream] = @(NO);
        if (!gTrackConfirmedPlaying) {
            gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = @(0.0);
        }

        if (coverUrl.length > 8 && [coverUrl isEqualToString:gNowPlayingCoverURL] && gNowPlayingArtworkImage) {
            UIImage *cachedImg = gNowPlayingArtworkImage;
            gNowPlayingInfo[MPMediaItemPropertyArtwork] = [[MPMediaItemArtwork alloc]
                initWithBoundsSize:cachedImg.size
                    requestHandler:^UIImage * _Nonnull(CGSize size) {
                        (void)size;
                        return cachedImg;
                    }];
        }

        uint64_t expectedGen = gActiveMediaGen;
        spotirust_ios_enforce_remote_commands_main(NO);
        spotirust_ios_apply_now_playing_main();
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(300 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
            if (gActiveMediaGen != expectedGen) return;
            spotirust_ios_enforce_remote_commands_main(NO);
            spotirust_ios_apply_now_playing_main();
        });

        if (coverUrl.length > 8 && ([coverUrl hasPrefix:@"https://"] || [coverUrl hasPrefix:@"http://"]) &&
            ![coverUrl isEqualToString:gNowPlayingCoverURL]) {
            gNowPlayingCoverURL = [coverUrl copy];
            NSURL *u = [NSURL URLWithString:coverUrl];
            if (u) {
                [[[NSURLSession sharedSession] dataTaskWithURL:u completionHandler:^(NSData *data, NSURLResponse *resp, NSError *err) {
                    (void)resp;
                    if (err || data.length < 256) return;
                    UIImage *img = [UIImage imageWithData:data];
                    if (!img) return;
                    dispatch_async(dispatch_get_main_queue(), ^{
                        if (gActiveMediaGen != expectedGen) return;
                        if (![gNowPlayingCoverURL isEqualToString:coverUrl]) return;
                        gNowPlayingArtworkImage = img;
                        gNowPlayingInfo[MPMediaItemPropertyArtwork] = [[MPMediaItemArtwork alloc]
                            initWithBoundsSize:img.size
                                requestHandler:^UIImage * _Nonnull(CGSize size) {
                                    (void)size;
                                    return img;
                                }];
                        spotirust_ios_apply_now_playing_main();
                    });
                }] resume];
            }
        }
    });
}

void spotirust_ios_media_set_metadata(
    const char * _Nullable title_utf8,
    const char * _Nullable artist_utf8,
    const char * _Nullable album_utf8,
    const char * _Nullable cover_url_utf8,
    double duration_sec
) {
    spotirust_ios_media_set_track_metadata(0, "", title_utf8, artist_utf8, album_utf8, cover_url_utf8, duration_sec);
}

void spotirust_ios_media_set_track_playback_ex(
    uint64_t gen,
    const char * _Nullable track_id_utf8,
    int is_playing,
    double position_sec,
    double duration_sec,
    int force_enforce
) {
    spotirust_media_init_globals();
    NSString *trackId = track_id_utf8 ? [NSString stringWithUTF8String:track_id_utf8] : @"";
    dispatch_async(dispatch_get_main_queue(), ^{
        if (gen > 0) {
            if (gen < gActiveMediaGen || (gIgnoreMediaGen > 0 && gen <= gIgnoreMediaGen)) {
                return;
            }
            if (gen > gActiveMediaGen) {
                gActiveMediaGen = gen;
                gIgnoreMediaGen = 0;
                gTrackConfirmedPlaying = NO;
                if (trackId.length > 0) {
                    gActiveTrackId = [trackId copy];
                }
            }
        }
        if (gen == gActiveMediaGen && gActiveTrackId.length > 0 && trackId.length > 0 && ![gActiveTrackId isEqualToString:trackId]) {
            return;
        }

        // IMPORTANT: NEVER call AVAudioSession setCategory repeatedly during active playback or
        // foreground transitions! Only initialize once if not yet activated.
        if (!gAudioSessionActivatedOnce) {
            spotirust_activate_playback_session(YES);
        }

        if (is_playing == 0) {
            gTrackConfirmedPlaying = NO;
        }
        int effectivePlaying = (is_playing != 0 && gTrackConfirmedPlaying) ? 1 : 0;
        gLastKnownPlaying = (effectivePlaying != 0);
        double safePos = (isfinite(position_sec) && position_sec >= 0.0) ? position_sec : 0.0;
        gNowPlayingInfo[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(safePos);
        gNowPlayingInfo[MPNowPlayingInfoPropertyDefaultPlaybackRate] = @(1.0);
        gNowPlayingInfo[MPNowPlayingInfoPropertyPlaybackRate] = effectivePlaying ? @(1.0) : @(0.0);
        if (isfinite(duration_sec) && duration_sec > 0.0) {
            gNowPlayingInfo[MPMediaItemPropertyPlaybackDuration] = @(duration_sec);
        }
        uint64_t expectedGen = gActiveMediaGen;
        spotirust_ios_enforce_remote_commands_main(NO);
        spotirust_ios_apply_now_playing_main();

        if (force_enforce) {
            // Re-apply MPRemoteCommandCenter (strictly |< and >|, zero skip/seek) + MPNowPlayingInfoCenter
            // after WKWebView settles (300ms and 900ms), guarded by expectedGen!
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(300 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
                if (gActiveMediaGen != expectedGen) return;
                spotirust_ios_enforce_remote_commands_main(NO);
                spotirust_ios_apply_now_playing_main();
            });
            if (effectivePlaying) {
                dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(900 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
                    if (gActiveMediaGen != expectedGen) return;
                    spotirust_ios_enforce_remote_commands_main(NO);
                    spotirust_ios_apply_now_playing_main();
                });
            }
        }
    });
}

void spotirust_ios_media_set_playback_ex(int is_playing, double position_sec, double duration_sec, int force_enforce) {
    spotirust_ios_media_set_track_playback_ex(0, "", is_playing, position_sec, duration_sec, force_enforce);
}

void spotirust_ios_haptic(int style) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (style == 2) {
            UISelectionFeedbackGenerator *sel = [[UISelectionFeedbackGenerator alloc] init];
            [sel prepare];
            [sel selectionChanged];
        } else {
            UIImpactFeedbackStyle impactStyle = (style == 1)
                ? UIImpactFeedbackStyleMedium
                : UIImpactFeedbackStyleLight;
            UIImpactFeedbackGenerator *gen = [[UIImpactFeedbackGenerator alloc] initWithStyle:impactStyle];
            [gen prepare];
            [gen impactOccurred];
        }
    });
}

void spotirust_ios_media_set_playback(int is_playing, double position_sec) {
    spotirust_ios_media_set_playback_ex(is_playing, position_sec, 0.0, is_playing ? 1 : 0);
}

void spotirust_ios_media_set_stopped(void) {
    spotirust_media_init_globals();
    dispatch_async(dispatch_get_main_queue(), ^{
        gLastKnownPlaying = NO;
        gTrackConfirmedPlaying = NO;
        gSkipResolveInFlight = NO;
        gActiveTrackId = nil;
        gIgnoreMediaGen = gActiveMediaGen;
        [[SpotiRustDualDeckEngine shared] stopAllDecks];
        [[SpotiRustAVEngine shared] stopPlayback];
        spotirust_ios_end_bg_resolve_task_main();
        [gNowPlayingInfo removeAllObjects];
        gNowPlayingCoverURL = nil;
        gNowPlayingArtworkImage = nil;
        [gNextTrackInfo removeAllObjects];
        [gPrevTrackInfo removeAllObjects];
        gNextCoverURL = nil;
        gNextArtworkImage = nil;
        gPrevCoverURL = nil;
        gPrevArtworkImage = nil;
        MPNowPlayingInfoCenter *center = [MPNowPlayingInfoCenter defaultCenter];
        center.nowPlayingInfo = nil;
        if (@available(iOS 13.0, *)) {
            center.playbackState = MPNowPlayingPlaybackStateStopped;
        }
    });
}

char * _Nullable spotirust_ios_media_pop_event(void) {
    spotirust_media_init_globals();
    NSString *ev = nil;
    [gMediaLock lock];
    if (gMediaEventQueue.count > 0) {
        ev = gMediaEventQueue[0];
        [gMediaEventQueue removeObjectAtIndex:0];
    }
    [gMediaLock unlock];
    if (!ev) return NULL;
    const char *utf8 = [ev UTF8String];
    return utf8 ? strdup(utf8) : NULL;
}

// MARK: - Native iOS Audio Session (Playback even in Silent mode & Lock Screen) + WKWebView Configuration

static void spotirust_activate_playback_session(BOOL forceReactivate) {
    AVAudioSession *session = [AVAudioSession sharedInstance];
    NSError *err = nil;
    // Конфигурируем категорию ОДИН раз при запуске (или при реальном сбросе после звонка/Siri).
    // Никогда не перенастраиваем setCategory во время активной игры / возврата из фона!
    if (!gAudioSessionActivatedOnce) {
        [session setCategory:AVAudioSessionCategoryPlayback
                        mode:AVAudioSessionModeDefault
                     options:0
                       error:&err];
        [session setActive:YES error:&err];
        gAudioSessionActivatedOnce = YES;
        return;
    }
    if (forceReactivate) {
        BOOL hasMixWithOthers = (session.categoryOptions & AVAudioSessionCategoryOptionMixWithOthers) != 0;
        if (![session.category isEqualToString:AVAudioSessionCategoryPlayback] || hasMixWithOthers) {
            [session setCategory:AVAudioSessionCategoryPlayback
                            mode:AVAudioSessionModeDefault
                         options:0
                           error:&err];
        }
        BOOL ok = [session setActive:YES error:&err];
        if (!ok || err != nil) {
            NSLog(@"[AudioSession] setActive retry after error: %@", err);
            err = nil;
            [session setCategory:AVAudioSessionCategoryPlayback
                            mode:AVAudioSessionModeDefault
                         options:0
                           error:&err];
            err = nil;
            [session setActive:YES error:&err];
        }
    }
}

void spotirust_ios_configure_audio(void) {
    if ([NSThread isMainThread]) {
        spotirust_activate_playback_session(YES);
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            spotirust_activate_playback_session(YES);
        });
    }
}

// Легковесный асинхронный мост WKScriptMessageHandler ("spBridge"):
// позволяет JS передавать mediaSync / haptic / log напрямую в Obj-C БЕЗ синхронных XHR
// в dioxus://index.html/__events, без ререндеров VDOM в фоне и без утечек NSData в wry.
@interface SpotiRustBridgeHandler : NSObject <WKScriptMessageHandler>
@end

@implementation SpotiRustBridgeHandler
- (void)userContentController:(WKUserContentController *)userContentController
      didReceiveScriptMessage:(WKScriptMessage *)message {
    (void)userContentController;
    if (![message.body isKindOfClass:[NSDictionary class]]) return;
    NSDictionary *dict = (NSDictionary *)message.body;
    NSString *type = [dict[@"type"] isKindOfClass:[NSString class]] ? dict[@"type"] : nil;
    if (!type) return;

    uint64_t msgGen = [dict[@"gen"] respondsToSelector:@selector(unsignedLongLongValue)] ? [dict[@"gen"] unsignedLongLongValue] : 0;
    NSString *msgTid = [dict[@"trackId"] isKindOfClass:[NSString class]] ? dict[@"trackId"] : @"";

    if ([type isEqualToString:@"mediaSync"]) {
        if (msgGen > 0 && (msgGen < gActiveMediaGen || (gIgnoreMediaGen > 0 && msgGen <= gIgnoreMediaGen))) {
            return;
        }
        if (msgGen == 0 && gActiveMediaGen > 0) {
            return;
        }
        if (msgGen > gActiveMediaGen) {
            gActiveMediaGen = msgGen;
            gIgnoreMediaGen = 0;
            gActiveTrackId = msgTid.length > 0 ? [msgTid copy] : nil;
            gTrackConfirmedPlaying = NO;
        } else if (gActiveTrackId.length > 0 && msgTid.length > 0 && ![gActiveTrackId isEqualToString:msgTid]) {
            return;
        }

        int playing = [dict[@"playing"] respondsToSelector:@selector(intValue)] ? [dict[@"playing"] intValue] : 0;
        double pos = [dict[@"pos"] respondsToSelector:@selector(doubleValue)] ? [dict[@"pos"] doubleValue] : 0.0;
        double dur = [dict[@"dur"] respondsToSelector:@selector(doubleValue)] ? [dict[@"dur"] doubleValue] : 0.0;
        int force = [dict[@"force"] respondsToSelector:@selector(intValue)] ? [dict[@"force"] intValue] : 0;
        int keepAlive = [dict[@"keepAlive"] respondsToSelector:@selector(intValue)] ? [dict[@"keepAlive"] intValue] : 0;
        int started = [dict[@"started"] respondsToSelector:@selector(intValue)] ? [dict[@"started"] intValue] : 0;
        int notifyRustPause = [dict[@"notifyRustPause"] respondsToSelector:@selector(intValue)] ? [dict[@"notifyRustPause"] intValue] : 0;
        int userPausedFlag = [dict[@"userPaused"] respondsToSelector:@selector(intValue)] ? [dict[@"userPaused"] intValue] : 0;

        BOOL hasPendingEvents = NO;
        spotirust_media_init_globals();
        [gMediaLock lock];
        hasPendingEvents = (gMediaEventQueue.count > 0);
        [gMediaLock unlock];

        if (started && playing) {
            gTrackConfirmedPlaying = YES;
            gSkipResolveInFlight = NO;
            if (msgGen > 0) {
                spotirust_enqueue_media_event([NSString stringWithFormat:@"deck_playing:%llu", msgGen]);
            }
            if (!hasPendingEvents) {
                spotirust_ios_schedule_bg_task_grace_end_main();
            }
        } else if (!playing) {
            gTrackConfirmedPlaying = NO;
            if (!keepAlive) {
                gSkipResolveInFlight = NO;
            }
            if (notifyRustPause && userPausedFlag && msgGen > 0 && msgGen == gActiveMediaGen) {
                spotirust_enqueue_media_event([NSString stringWithFormat:@"deck_paused:%llu", msgGen]);
            }
        }

        if (force) {
            NSString *title = [dict[@"title"] isKindOfClass:[NSString class]] ? dict[@"title"] : nil;
            if (title.length > 0) {
                NSString *artist = [dict[@"artist"] isKindOfClass:[NSString class]] ? dict[@"artist"] : @"";
                NSString *album = [dict[@"album"] isKindOfClass:[NSString class]] ? dict[@"album"] : @"";
                NSString *cover = [dict[@"cover"] isKindOfClass:[NSString class]] ? dict[@"cover"] : @"";
                spotirust_ios_media_set_track_metadata(
                    msgGen,
                    msgTid.UTF8String,
                    title.UTF8String,
                    artist.UTF8String,
                    album.UTF8String,
                    cover.UTF8String,
                    dur > 0.0 ? dur : 0.0
                );
            }
        }

        int effectivePlaying = (playing && gTrackConfirmedPlaying) ? 1 : 0;
        spotirust_ios_media_set_track_playback_ex(msgGen, msgTid.UTF8String, effectivePlaying, pos, dur, force);
    } else if ([type isEqualToString:@"keepAliveStart"]) {
        // AVQueuePlayer работает нативно в host-процессе — silent keep-alive больше не требуется.
        spotirust_ios_begin_bg_resolve_task_main();
    } else if ([type isEqualToString:@"keepAliveStop"]) {
        gSkipResolveInFlight = NO;
    } else if ([type isEqualToString:@"activateSession"]) {
        spotirust_activate_playback_session(YES);
    } else if ([type isEqualToString:@"beginBgTask"]) {
        if (msgGen > 0 && (msgGen < gActiveMediaGen || (gIgnoreMediaGen > 0 && msgGen <= gIgnoreMediaGen))) {
            return;
        }
        gSkipResolveInFlight = YES;
        spotirust_ios_begin_bg_resolve_task_main();
    } else if ([type isEqualToString:@"endBgTask"]) {
        if (msgGen > 0 && (msgGen < gActiveMediaGen || (gIgnoreMediaGen > 0 && msgGen <= gIgnoreMediaGen))) {
            return;
        }
        BOOL hasPendingEvents = NO;
        spotirust_media_init_globals();
        [gMediaLock lock];
        hasPendingEvents = (gMediaEventQueue.count > 0);
        [gMediaLock unlock];
        if (!hasPendingEvents) {
            gSkipResolveInFlight = NO;
            spotirust_ios_schedule_bg_task_grace_end_main();
        }
    } else if ([type isEqualToString:@"haptic"]) {
        int style = [dict[@"style"] respondsToSelector:@selector(intValue)] ? [dict[@"style"] intValue] : 0;
        spotirust_ios_haptic(style);
    } else if ([type isEqualToString:@"cinemaNativePip"]) {
        NSString *u = [dict[@"url"] isKindOfClass:[NSString class]] ? dict[@"url"] : nil;
        double pos = [dict[@"pos"] respondsToSelector:@selector(doubleValue)] ? [dict[@"pos"] doubleValue] : 0.0;
        if (u.length > 0) {
            spotirust_ios_cinema_start_native_pip(u.UTF8String, pos);
        }
    } else if ([type isEqualToString:@"cinemaNativePipStop"]) {
        spotirust_ios_cinema_stop_native_pip();
    } else if ([type isEqualToString:@"log"]) {
        NSString *line = [dict[@"line"] isKindOfClass:[NSString class]] ? dict[@"line"] : nil;
        if (line.length > 0) {
            NSLog(@"%@", line);
        }
    }
}
@end

// MARK: - Native Cinema Picture-in-Picture (AVPictureInPictureController for direct .m3u8/.mp4)

static void *kSpotiRustPipPossibleCtx = &kSpotiRustPipPossibleCtx;

@interface SpotiRustCinemaPipController : NSObject <AVPictureInPictureControllerDelegate>
@property (nonatomic, strong) AVPlayer *player;
@property (nonatomic, strong) AVPlayerLayer *playerLayer;
@property (nonatomic, strong) UIView *hostView;
@property (nonatomic, strong) AVPictureInPictureController *pipController;
@property (nonatomic, assign) BOOL observingPossible;
@property (nonatomic, assign) BOOL pendingStartPip;
+ (instancetype)shared;
- (void)startWithURLString:(NSString *)urlStr position:(double)posSec;
- (void)stop;
@end

@implementation SpotiRustCinemaPipController

+ (instancetype)shared {
    static SpotiRustCinemaPipController *inst = nil;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        inst = [[SpotiRustCinemaPipController alloc] init];
    });
    return inst;
}

- (UIView * _Nullable)activeRootView {
    NSSet<UIScene *> *scenes = UIApplication.sharedApplication.connectedScenes;
    for (UIScene *scene in scenes) {
        if (![scene isKindOfClass:[UIWindowScene class]]) continue;
        UIWindowScene *ws = (UIWindowScene *)scene;
        for (UIWindow *w in ws.windows) {
            if (w.isKeyWindow && w.rootViewController.view != nil) {
                return w.rootViewController.view;
            }
        }
    }
    for (UIScene *scene in scenes) {
        if (![scene isKindOfClass:[UIWindowScene class]]) continue;
        UIWindowScene *ws = (UIWindowScene *)scene;
        for (UIWindow *w in ws.windows) {
            if (!w.isHidden && w.rootViewController.view != nil) {
                return w.rootViewController.view;
            }
        }
    }
    return nil;
}

- (void)startWithURLString:(NSString *)urlStr position:(double)posSec {
    if (!urlStr || urlStr.length == 0) return;
    if (![AVPictureInPictureController isPictureInPictureSupported]) {
        NSLog(@"[SpotiRust][PiP] AVPictureInPictureController not supported on this device");
        return;
    }
    NSURL *url = [NSURL URLWithString:urlStr];
    if (!url) return;

    [self stop];
    spotirust_activate_playback_session(YES);

    UIView *rootView = [self activeRootView];
    if (!rootView) return;

    UIView *host = [[UIView alloc] initWithFrame:CGRectMake(0, 0, 2, 2)];
    host.userInteractionEnabled = NO;
    host.backgroundColor = [UIColor clearColor];
    host.alpha = 0.01;
    [rootView addSubview:host];
    self.hostView = host;

    AVPlayerItem *item = [AVPlayerItem playerItemWithURL:url];
    AVPlayer *pl = [AVPlayer playerWithPlayerItem:item];
    pl.allowsExternalPlayback = YES;
    self.player = pl;

    AVPlayerLayer *layer = [AVPlayerLayer playerLayerWithPlayer:pl];
    layer.frame = host.bounds;
    layer.videoGravity = AVLayerVideoGravityResizeAspect;
    [host.layer addSublayer:layer];
    self.playerLayer = layer;

    AVPictureInPictureController *pip = [[AVPictureInPictureController alloc] initWithPlayerLayer:layer];
    pip.delegate = self;
    if (@available(iOS 14.2, *)) {
        pip.canStartPictureInPictureAutomaticallyFromInline = YES;
    }
    self.pipController = pip;
    self.pendingStartPip = YES;
    [pip addObserver:self
          forKeyPath:@"pictureInPicturePossible"
             options:NSKeyValueObservingOptionNew
             context:kSpotiRustPipPossibleCtx];
    self.observingPossible = YES;

    if (posSec > 1.0 && isfinite(posSec)) {
        CMTime target = CMTimeMakeWithSeconds(posSec, 600);
        [pl seekToTime:target toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero];
    }
    [pl play];

    if (pip.isPictureInPicturePossible) {
        self.pendingStartPip = NO;
        [pip startPictureInPicture];
    }
}

- (void)observeValueForKeyPath:(NSString *)keyPath
                      ofObject:(id)object
                        change:(NSDictionary<NSKeyValueChangeKey, id> *)change
                       context:(void *)context {
    if (context == kSpotiRustPipPossibleCtx) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (self.pendingStartPip && self.pipController.isPictureInPicturePossible) {
                self.pendingStartPip = NO;
                [self.pipController startPictureInPicture];
            }
        });
        return;
    }
    [super observeValueForKeyPath:keyPath ofObject:object change:change context:context];
}

- (void)stop {
    self.pendingStartPip = NO;
    if (self.observingPossible && self.pipController) {
        @try {
            [self.pipController removeObserver:self
                                    forKeyPath:@"pictureInPicturePossible"
                                       context:kSpotiRustPipPossibleCtx];
        } @catch (NSException * _Nullable ex) {
            (void)ex;
        }
        self.observingPossible = NO;
    }
    if (self.pipController.isPictureInPictureActive) {
        [self.pipController stopPictureInPicture];
    }
    self.pipController.delegate = nil;
    self.pipController = nil;
    [self.player pause];
    self.player = nil;
    [self.playerLayer removeFromSuperlayer];
    self.playerLayer = nil;
    [self.hostView removeFromSuperview];
    self.hostView = nil;
}

- (void)pictureInPictureControllerDidStopPictureInPicture:(AVPictureInPictureController *)pictureInPictureController {
    (void)pictureInPictureController;
    dispatch_async(dispatch_get_main_queue(), ^{
        [self stop];
    });
}

- (void)pictureInPictureController:(AVPictureInPictureController *)pictureInPictureController
failedToStartPictureInPictureWithError:(NSError *)error {
    (void)pictureInPictureController;
    NSLog(@"[SpotiRust][PiP] failedToStart: %@", error.localizedDescription);
    dispatch_async(dispatch_get_main_queue(), ^{
        [self stop];
    });
}

@end

void spotirust_ios_set_cinema_active(int active) {
    dispatch_async(dispatch_get_main_queue(), ^{
        gCinemaActive = (active != 0);
        if (gCinemaActive) {
            // Держим AVAudioSession в AVAudioSessionCategoryPlayback активной — требуется iOS для PiP!
            spotirust_activate_playback_session(NO);
        } else {
            [[SpotiRustCinemaPipController shared] stop];
        }
    });
}

void spotirust_ios_cinema_start_native_pip(const char *url_utf8, double position_sec) {
    if (url_utf8 == NULL) return;
    NSString *urlStr = [NSString stringWithUTF8String:url_utf8];
    if (!urlStr || urlStr.length == 0) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustCinemaPipController shared] startWithURLString:urlStr position:position_sec];
    });
}

void spotirust_ios_cinema_stop_native_pip(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [[SpotiRustCinemaPipController shared] stop];
    });
}

@interface WKWebView (SpotiRustAudio)
- (instancetype)initWithSpotiRustFrame:(CGRect)frame configuration:(WKWebViewConfiguration *)configuration;
- (void)setSpotiRustNavigationDelegate:(id<WKNavigationDelegate> _Nullable)delegate;
- (void)setSpotiRustUIDelegate:(id<WKUIDelegate> _Nullable)delegate;
@end

// MARK: - iOS WKWebView Ad / Popunder / Redirect Guards (main app WebView only; Auth sheet untouched)

static BOOL spotirust_ios_is_allowed_main_url(NSURL * _Nullable url) {
    if (!url) return YES;
    NSString *lower = url.absoluteString.lowercaseString ?: @"";
    if (lower.length == 0) return YES;
    return [lower hasPrefix:@"dioxus://"]
        || [lower hasPrefix:@"http://dioxus."]
        || [lower hasPrefix:@"https://dioxus."]
        || [lower hasPrefix:@"wry://"]
        || [lower hasPrefix:@"http://127.0.0.1"]
        || [lower hasPrefix:@"http://localhost"]
        || [lower hasPrefix:@"about:"]
        || [lower hasPrefix:@"blob:"]
        || [lower hasPrefix:@"data:"];
}

static BOOL spotirust_ios_is_blocked_ad_url(NSURL * _Nullable url) {
    if (!url) return NO;
    NSString *scheme = url.scheme.lowercaseString ?: @"";
    if (scheme.length > 0
        && ![scheme isEqualToString:@"http"]
        && ![scheme isEqualToString:@"https"]
        && ![scheme isEqualToString:@"about"]
        && ![scheme isEqualToString:@"blob"]
        && ![scheme isEqualToString:@"data"]
        && ![scheme isEqualToString:@"dioxus"]) {
        return YES;
    }
    NSString *lower = url.absoluteString.lowercaseString ?: @"";
    static NSArray<NSString *> *sBlockedFragments = nil;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        sBlockedFragments = @[
            @"aliexpress.", @"alitems.", @"s.click.", @"doubleclick.",
            @"googlesyndication.", @"googleadservices.", @"popads.", @"popcash.",
            @"exoclick.", @"juicyads.", @"onclickalgo.", @"onclickperformance.",
            @"highperformanceformat.", @"adsterra.", @"propellerads.", @"hilltopads.",
            @"clickadu.", @"adskeeper.", @"mgid.", @"trafficjunky.", @"traffichunt.",
            @"bongacams.", @"chaturbate.", @"stripchat.", @"bet365", @"1xbet",
            @"mostbet", @"melbet", @"fonbet", @"parimatch", @"winline", @"olimpbet",
            @"pin-up", @"vavada", @"stake.com", @"bc.game", @"t.me/", @"vk.com/away"
        ];
    });
    for (NSString *frag in sBlockedFragments) {
        if ([lower containsString:frag]) {
            return YES;
        }
    }
    return NO;
}

static void *kSpotiRustNavProxyKey = &kSpotiRustNavProxyKey;
static void *kSpotiRustUIProxyKey = &kSpotiRustUIProxyKey;

@interface SpotiRustNavGuardProxy : NSObject <WKNavigationDelegate>
@property (nonatomic, strong) id<WKNavigationDelegate> inner;
- (instancetype)initWithInner:(id<WKNavigationDelegate> _Nullable)inner;
@end

@implementation SpotiRustNavGuardProxy

- (instancetype)initWithInner:(id<WKNavigationDelegate> _Nullable)inner {
    self = [super init];
    if (self) {
        _inner = inner;
    }
    return self;
}

- (BOOL)respondsToSelector:(SEL)aSelector {
    if ([super respondsToSelector:aSelector]) return YES;
    return [self.inner respondsToSelector:aSelector];
}

- (id)forwardingTargetForSelector:(SEL)aSelector {
    if ([self.inner respondsToSelector:aSelector]) {
        return self.inner;
    }
    return [super forwardingTargetForSelector:aSelector];
}

- (void)webView:(WKWebView *)webView
decidePolicyForNavigationAction:(WKNavigationAction *)navigationAction
decisionHandler:(void (^)(WKNavigationActionPolicy))decisionHandler {
    // 1. Любой popup / target="_blank" / window.open -> жёсткий Cancel (никакого Safari/AliExpress)
    if (navigationAction.targetFrame == nil) {
        decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    NSURL *reqURL = navigationAction.request.URL;
    // 2. Блокируем внешние схемы (aliexpress://, itms-apps://, tg://, intent://) и рекламные домены
    if (spotirust_ios_is_blocked_ad_url(reqURL)) {
        decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    // 3. Главный фрейм может навигироваться только в пределах локального origin приложения
    if (navigationAction.targetFrame.isMainFrame) {
        if (!spotirust_ios_is_allowed_main_url(reqURL)) {
            decisionHandler(WKNavigationActionPolicyCancel);
            return;
        }
        if ([self.inner respondsToSelector:@selector(webView:decidePolicyForNavigationAction:decisionHandler:)]) {
            [self.inner webView:webView decidePolicyForNavigationAction:navigationAction decisionHandler:decisionHandler];
            return;
        }
        decisionHandler(WKNavigationActionPolicyAllow);
        return;
    }
    // 4. Субфреймы (балансеры видео) с валидной http(s) схемой и не из чёрного списка — разрешаем напрямую
    decisionHandler(WKNavigationActionPolicyAllow);
}

@end

@interface SpotiRustUIGuardProxy : NSObject <WKUIDelegate>
@property (nonatomic, strong) id<WKUIDelegate> inner;
- (instancetype)initWithInner:(id<WKUIDelegate> _Nullable)inner;
@end

@implementation SpotiRustUIGuardProxy

- (instancetype)initWithInner:(id<WKUIDelegate> _Nullable)inner {
    self = [super init];
    if (self) {
        _inner = inner;
    }
    return self;
}

- (BOOL)respondsToSelector:(SEL)aSelector {
    if ([super respondsToSelector:aSelector]) return YES;
    return [self.inner respondsToSelector:aSelector];
}

- (id)forwardingTargetForSelector:(SEL)aSelector {
    if ([self.inner respondsToSelector:aSelector]) {
        return self.inner;
    }
    return [super forwardingTargetForSelector:aSelector];
}

- (WKWebView * _Nullable)webView:(WKWebView *)webView
  createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
             forNavigationAction:(WKNavigationAction *)navigationAction
                  windowFeatures:(WKWindowFeatures *)windowFeatures {
    (void)webView;
    (void)configuration;
    (void)navigationAction;
    (void)windowFeatures;
    // Запрещаем создание всплывающих окон и попандеров из iframe-балансеров
    return nil;
}

@end

@implementation WKWebView (SpotiRustAudio)

+ (void)load {
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        // 1. Swizzle WKWebView initWithFrame:configuration: + setNavigationDelegate: + setUIDelegate:.
        //    NEVER reload WKWebView (breaks Dioxus 0.6 MutationState.templates) and NEVER
        //    mutate TaoUIView0 / call layoutIfNeeded during UIKit foreground transitions!
        Class wkClass = [WKWebView class];
        Method origMethod = class_getInstanceMethod(wkClass, @selector(initWithFrame:configuration:));
        Method swizMethod = class_getInstanceMethod(wkClass, @selector(initWithSpotiRustFrame:configuration:));
        if (origMethod && swizMethod) {
            method_exchangeImplementations(origMethod, swizMethod);
        }
        Method origNav = class_getInstanceMethod(wkClass, @selector(setNavigationDelegate:));
        Method swizNav = class_getInstanceMethod(wkClass, @selector(setSpotiRustNavigationDelegate:));
        if (origNav && swizNav) {
            method_exchangeImplementations(origNav, swizNav);
        }
        Method origUI = class_getInstanceMethod(wkClass, @selector(setUIDelegate:));
        Method swizUI = class_getInstanceMethod(wkClass, @selector(setSpotiRustUIDelegate:));
        if (origUI && swizUI) {
            method_exchangeImplementations(origUI, swizUI);
        }

        // 2. Activate AVAudioSessionCategoryPlayback once at launch and re-activate ONLY after
        //    real system audio interruptions (phone call / Siri) — never re-set category on normal
        //    foreground return / Dynamic Island tap so active playback is never interrupted!
        dispatch_async(dispatch_get_main_queue(), ^{
            spotirust_activate_playback_session(YES);
            spotirust_widget_init_globals();
            spotirust_media_init_globals();
            [[UIApplication sharedApplication] beginReceivingRemoteControlEvents];
            spotirust_ios_enforce_remote_commands_main(YES);
            spotirust_install_url_scheme_hook();
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
                spotirust_ingest_widget_command_file();
            });

            CFNotificationCenterAddObserver(
                CFNotificationCenterGetDarwinNotifyCenter(),
                NULL,
                spotirust_darwin_widget_cb,
                kSpotiRustWidgetCmdNotif,
                NULL,
                CFNotificationSuspensionBehaviorDeliverImmediately
            );

            NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
            [nc addObserverForName:AVAudioSessionInterruptionNotification
                            object:[AVAudioSession sharedInstance]
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:^(NSNotification * _Nonnull note) {
                            NSNumber *typeVal = note.userInfo[AVAudioSessionInterruptionTypeKey];
                            if (!typeVal) return;
                            AVAudioSessionInterruptionType itype = (AVAudioSessionInterruptionType)typeVal.unsignedIntegerValue;
                            SpotiRustAVEngine *engine = [SpotiRustAVEngine shared];
                            if (itype == AVAudioSessionInterruptionTypeBegan) {
                                // Игнорируем AppWasSuspended / WasSuspendedKey и BuiltInMicMuted по документации Apple
                                NSNumber *wasSusp = note.userInfo[@"AVAudioSessionInterruptionWasSuspendedKey"];
                                NSNumber *reasonVal = nil;
                                if (@available(iOS 14.5, *)) {
                                    reasonVal = note.userInfo[AVAudioSessionInterruptionReasonKey];
                                }
                                if (wasSusp && wasSusp.boolValue) {
                                    return;
                                }
                                if (@available(iOS 14.5, *)) {
                                    if (reasonVal && (reasonVal.unsignedIntegerValue == AVAudioSessionInterruptionReasonAppWasSuspended
                                                      || reasonVal.unsignedIntegerValue == 2 /* BuiltInMicMuted */)) {
                                        return;
                                    }
                                }
                                // Реальное внешнее прерывание (звонок / Siri / другое приложение):
                                [[SpotiRustDualDeckEngine shared] handleInterruptionBegan];
                                engine.wasPlayingBeforeInterruption = (!engine.userPaused && engine.player.timeControlStatus != AVPlayerTimeControlStatusPaused);
                                engine.osInterrupted = YES;
                                [engine pausePlayback:NO];
                                spotirust_enqueue_media_event(@"os_pause");
                            } else if (itype == AVAudioSessionInterruptionTypeEnded) {
                                spotirust_drop_queued_media_events(@[@"os_pause"]);
                                engine.osInterrupted = NO;
                                spotirust_activate_playback_session(YES);
                                spotirust_ios_enforce_remote_commands_main(NO);
                                spotirust_ios_apply_now_playing_main();
                                BOOL dualResumed = [[SpotiRustDualDeckEngine shared] handleInterruptionEnded];
                                if (dualResumed) {
                                    spotirust_enqueue_media_event(@"os_resume");
                                }
                                if (!engine.userPaused && engine.wasPlayingBeforeInterruption) {
                                    engine.wasPlayingBeforeInterruption = NO;
                                    [engine resumePlayback];
                                    spotirust_enqueue_media_event(@"os_resume");
                                }
                            }
                        }];
            [nc addObserverForName:UIApplicationDidBecomeActiveNotification
                            object:nil
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:^(NSNotification * _Nonnull note) {
                            (void)note;
                            dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
                                spotirust_ingest_widget_command_file();
                            });
                            dispatch_async(dispatch_get_main_queue(), ^{
                                SpotiRustAVEngine *engine = [SpotiRustAVEngine shared];
                                BOOL alreadyActivelyPlaying = (engine.player.timeControlStatus == AVPlayerTimeControlStatusPlaying)
                                    || [[SpotiRustDualDeckEngine shared] isActivelyPlaying];
                                if (!alreadyActivelyPlaying && !gCinemaActive) {
                                    if (!gAudioSessionActivatedOnce) {
                                        spotirust_activate_playback_session(YES);
                                    }
                                    spotirust_ios_enforce_remote_commands_main(NO);
                                    NSString *title = gNowPlayingInfo[MPMediaItemPropertyTitle];
                                    if (title && title.length > 0) {
                                        spotirust_ios_apply_now_playing_main();
                                    }
                                    spotirust_enqueue_media_event(@"app_active");
                                }
                                WKWebView *wv = gMainWebView;
                                if (wv) {
                                    [wv evaluateJavaScript:@"if(window.__spKickDioxusEdits)window.__spKickDioxusEdits(false);" completionHandler:nil];
                                }
                            });
                        }];
            // Refresh MPNowPlayingInfoCenter on background transition so Dynamic Island shows artwork + wave
            // WITHOUT deactivating or re-configuring AVAudioSession (which would pause active WKWebView audio).
            // During active Cinema playback, do NOT overwrite NowPlaying or pause video so iOS PiP transitions cleanly.
            void (^onBackgroundTransition)(NSNotification * _Nonnull) = ^(NSNotification * _Nonnull note) {
                (void)note;
                if (gCinemaActive) {
                    return;
                }
                NSString *title = gNowPlayingInfo[MPMediaItemPropertyTitle];
                if (title && title.length > 0) {
                    spotirust_ios_apply_now_playing_main();
                    spotirust_ios_enforce_remote_commands_main(NO);
                    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(150 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
                        if (!gCinemaActive) {
                            spotirust_ios_apply_now_playing_main();
                            spotirust_ios_enforce_remote_commands_main(NO);
                        }
                    });
                    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(350 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
                        if (!gCinemaActive) {
                            spotirust_ios_apply_now_playing_main();
                        }
                    });
                }
            };
            [nc addObserverForName:UIApplicationWillResignActiveNotification
                            object:nil
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:onBackgroundTransition];
            [nc addObserverForName:UIApplicationDidEnterBackgroundNotification
                            object:nil
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:onBackgroundTransition];
            [nc addObserverForName:AVAudioSessionRouteChangeNotification
                            object:[AVAudioSession sharedInstance]
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:^(NSNotification * _Nonnull note) {
                            NSNumber *reasonVal = note.userInfo[AVAudioSessionRouteChangeReasonKey];
                            AVAudioSessionRouteChangeReason reason = reasonVal
                                ? (AVAudioSessionRouteChangeReason)reasonVal.unsignedIntegerValue
                                : AVAudioSessionRouteChangeReasonUnknown;
                            [[SpotiRustDualDeckEngine shared] handleRouteChange:reason];
                            if (reason == AVAudioSessionRouteChangeReasonOldDeviceUnavailable) {
                                // Наушники отключены — штатно ставим на паузу
                                [[SpotiRustAVEngine shared] pausePlayback:YES];
                                spotirust_enqueue_media_event(@"pause");
                            }
                            spotirust_ios_enforce_remote_commands_main(NO);
                            spotirust_ios_apply_now_playing_main();
                        }];
        });
    });
}

- (void)setSpotiRustNavigationDelegate:(id<WKNavigationDelegate> _Nullable)delegate {
    if (self == gMainWebView && delegate != nil && ![delegate isKindOfClass:[SpotiRustNavGuardProxy class]]) {
        SpotiRustNavGuardProxy *proxy = [[SpotiRustNavGuardProxy alloc] initWithInner:delegate];
        objc_setAssociatedObject(self, kSpotiRustNavProxyKey, proxy, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        [self setSpotiRustNavigationDelegate:proxy];
        return;
    }
    [self setSpotiRustNavigationDelegate:delegate];
}

- (void)setSpotiRustUIDelegate:(id<WKUIDelegate> _Nullable)delegate {
    if (self == gMainWebView && delegate != nil && ![delegate isKindOfClass:[SpotiRustUIGuardProxy class]]) {
        SpotiRustUIGuardProxy *proxy = [[SpotiRustUIGuardProxy alloc] initWithInner:delegate];
        objc_setAssociatedObject(self, kSpotiRustUIProxyKey, proxy, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        [self setSpotiRustUIDelegate:proxy];
        return;
    }
    [self setSpotiRustUIDelegate:delegate];
}

- (instancetype)initWithSpotiRustFrame:(CGRect)frame configuration:(WKWebViewConfiguration *)configuration {
    WKWebViewConfiguration *cfg = configuration ? configuration : [[WKWebViewConfiguration alloc] init];
    cfg.allowsInlineMediaPlayback = YES;
    cfg.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone;
    cfg.allowsAirPlayForMediaPlayback = YES;
    cfg.allowsPictureInPictureMediaPlayback = YES;
    if (cfg.websiteDataStore.isPersistent) {
        static SpotiRustBridgeHandler *sBridgeHandler = nil;
        static WKUserScript *sPipUserScript = nil;
        static WKUserScript *sAdGuardUserScript = nil;
        static dispatch_once_t bridgeOnce;
        dispatch_once(&bridgeOnce, ^{
            sBridgeHandler = [[SpotiRustBridgeHandler alloc] init];
            NSString *adGuardJs =
                @"(function(){"
                "if(window.__spAdGuardInstalled)return;"
                "window.__spAdGuardInstalled=true;"
                "try{Object.defineProperty(window,'open',{value:function(){return null;},writable:false,configurable:false});}catch(_){try{window.open=function(){return null;};}catch(__){}}"
                "var BAD=['aliexpress.','alitems.','s.click.','doubleclick.','googlesyndication.','googleadservices.','popads.','popcash.','exoclick.','juicyads.','onclickalgo.','onclickperformance.','highperformanceformat.','adsterra.','propellerads.','hilltopads.','clickadu.','adskeeper.','mgid.','trafficjunky.','traffichunt.','bongacams.','chaturbate.','stripchat.','bet365','1xbet','mostbet','melbet','fonbet','parimatch','winline','olimpbet','pin-up','vavada','stake.com','bc.game','t.me/','vk.com/away'];"
                "function isBad(u){if(!u)return false;var s=String(u).toLowerCase();if(/^(aliexpress|itms-apps|tg|intent|market|whatsapp|viber):/i.test(s))return true;for(var i=0;i<BAD.length;i++){if(s.indexOf(BAD[i])!==-1)return true;}return false;}"
                "function isLocal(){try{var p=String(window.location.protocol||'').toLowerCase();var h=String(window.location.hostname||'').toLowerCase();return p==='dioxus:'||p==='wry:'||h==='127.0.0.1'||h==='localhost'||h==='dioxus.localhost'||h==='dioxus.index.html';}catch(_){return false;}}"
                "try{var origClick=HTMLAnchorElement.prototype.click;HTMLAnchorElement.prototype.click=function(){var h=String(this.href||'');var t=String(this.target||'').toLowerCase();if(t==='_blank'||t==='_top'||t==='_parent'||isBad(h)||(!this.isConnected&&!isLocal()))return;return origClick.apply(this,arguments);};}catch(_){}"
                "document.addEventListener('click',function(e){"
                "  var el=e.target;if(!el)return;"
                "  var a=(el.closest&&el.closest('a[href]'))||null;"
                "  if(a){"
                "    var href=String(a.href||a.getAttribute('href')||'');"
                "    var tgt=String(a.target||'').toLowerCase();"
                "    if(tgt==='_blank'||tgt==='_top'||tgt==='_parent'||isBad(href)){e.preventDefault();e.stopImmediatePropagation();return;}"
                "    if(!isLocal()&&/^https?:\\/\\//i.test(href)){try{var pu=new URL(href,window.location.href);if(pu.hostname&&pu.hostname!==window.location.hostname){e.preventDefault();e.stopImmediatePropagation();return;}}catch(_){}}"
                "  }"
                "  if(!isLocal()&&el.nodeType===1){"
                "    var tag=String(el.tagName||'').toUpperCase();"
                "    if(tag!=='VIDEO'&&tag!=='BUTTON'&&tag!=='INPUT'&&tag!=='SELECT'&&tag!=='LABEL'&&tag!=='SVG'&&tag!=='PATH'){"
                "      try{"
                "        var cs=window.getComputedStyle(el);"
                "        var rect=el.getBoundingClientRect();"
                "        var hasV=!!document.querySelector('video,iframe');"
                "        var isTr=(parseFloat(cs.opacity||'1')<=0.05)||((cs.backgroundColor==='rgba(0, 0, 0, 0)'||cs.backgroundColor==='transparent')&&cs.backgroundImage==='none'&&!(el.innerText&&el.innerText.trim().length>0)&&!el.querySelector('button,svg,input,video,canvas'));"
                "        if(hasV&&isTr&&rect.width>=window.innerWidth*0.6&&rect.height>=window.innerHeight*0.6&&(cs.position==='fixed'||cs.position==='absolute')){e.preventDefault();e.stopImmediatePropagation();try{el.style.pointerEvents='none';}catch(__){}}"
                "      }catch(_){}"
                "    }"
                "  }"
                "},true);"
                "})();";
            sAdGuardUserScript = [[WKUserScript alloc] initWithSource:adGuardJs
                                                        injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                                     forMainFrameOnly:NO];
            NSString *pipJs =
                @"(function(){"
                "if(window.__spPipHelperInstalled)return;"
                "window.__spPipHelperInstalled=true;"
                "function unlockVideo(v){"
                "  if(!v||v.tagName!=='VIDEO')return;"
                "  try{v.removeAttribute('disablepictureinpicture');}catch(_){}"
                "  try{v.disablePictureInPicture=false;}catch(_){}"
                "  try{v.setAttribute('playsinline','');}catch(_){}"
                "  try{v.setAttribute('webkit-playsinline','true');}catch(_){}"
                "}"
                "function scanAll(){"
                "  try{var list=document.querySelectorAll('video');for(var i=0;i<list.length;i++)unlockVideo(list[i]);}catch(_){}"
                "}"
                "scanAll();"
                "try{"
                "  var mo=new MutationObserver(function(muts){"
                "    for(var i=0;i<muts.length;i++){"
                "      var m=muts[i];"
                "      if(m.type==='attributes'&&m.target&&m.target.tagName==='VIDEO'){unlockVideo(m.target);}"
                "      else if(m.addedNodes){"
                "        for(var j=0;j<m.addedNodes.length;j++){"
                "          var n=m.addedNodes[j];"
                "          if(!n||n.nodeType!==1)continue;"
                "          if(n.tagName==='VIDEO'){unlockVideo(n);}"
                "          else if(n.querySelectorAll){var sub=n.querySelectorAll('video');for(var k=0;k<sub.length;k++)unlockVideo(sub[k]);}"
                "        }"
                "      }"
                "    }"
                "  });"
                "  if(document.documentElement){mo.observe(document.documentElement,{childList:true,subtree:true,attributes:true,attributeFilter:['disablepictureinpicture']});}"
                "}catch(_){}"
                "function findBestVideo(){"
                "  var list=document.querySelectorAll('video');"
                "  var best=null;"
                "  for(var i=0;i<list.length;i++){"
                "    var v=list[i];unlockVideo(v);"
                "    if(!v.paused&&!v.ended&&v.readyState>=2)return v;"
                "    if(!best&&(v.currentSrc||v.src||v.readyState>=1))best=v;"
                "  }"
                "  return best||(list.length>0?list[0]:null);"
                "}"
                "function tryEnterPip(v){"
                "  if(!v)return false;"
                "  unlockVideo(v);"
                "  try{"
                "    if(typeof v.webkitSupportsPresentationMode==='function'&&v.webkitSupportsPresentationMode('picture-in-picture')&&typeof v.webkitSetPresentationMode==='function'){"
                "      v.webkitSetPresentationMode(v.webkitPresentationMode==='picture-in-picture'?'inline':'picture-in-picture');"
                "      return true;"
                "    }"
                "  }catch(_){}"
                "  try{"
                "    if(typeof v.webkitSetPresentationMode==='function'){"
                "      v.webkitSetPresentationMode('picture-in-picture');"
                "      return true;"
                "    }"
                "  }catch(_){}"
                "  try{"
                "    if(typeof v.webkitEnterFullscreen==='function'){"
                "      v.webkitEnterFullscreen();"
                "      return true;"
                "    }"
                "  }catch(_){}"
                "  return false;"
                "}"
                "window.addEventListener('message',function(ev){"
                "  if(!ev)return;"
                "  var d=ev.data;"
                "  if(d==='spotirust-enter-pip'||(d&&d.type==='spotirust-enter-pip')){"
                "    var v=findBestVideo();"
                "    if(!tryEnterPip(v)){"
                "      try{var frames=document.querySelectorAll('iframe');for(var i=0;i<frames.length;i++){if(frames[i].contentWindow)frames[i].contentWindow.postMessage('spotirust-enter-pip','*');}}catch(_){}"
                "    }"
                "  }"
                "},false);"
                "})();";
            sPipUserScript = [[WKUserScript alloc] initWithSource:pipJs
                                                    injectionTime:WKUserScriptInjectionTimeAtDocumentEnd
                                                 forMainFrameOnly:NO];
        });
        [cfg.userContentController removeScriptMessageHandlerForName:@"spBridge"];
        [cfg.userContentController addScriptMessageHandler:sBridgeHandler name:@"spBridge"];
        [cfg.userContentController addUserScript:sAdGuardUserScript];
        [cfg.userContentController addUserScript:sPipUserScript];
    }
    self = [self initWithSpotiRustFrame:frame configuration:cfg];
    if (self) {
        UIColor *bg = spotirust_bg_color();
        // Фикс бага wry-0.45.0 (setAutoresizingMask:31 вызывается ДО initWithFrame:, из-за чего сбрасывается в 0):
        // задаём корректную маску ПОСЛЕ initWithFrame:, чтобы WKWebView всегда заполнял экран без ручного layoutIfNeeded!
        self.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
        if (cfg.websiteDataStore.isPersistent) {
            gMainWebView = self;
            // Устанавливаем UI guard-прокси сразу на случай, если wry ещё не назначил UIDelegate
            if (!self.UIDelegate) {
                SpotiRustUIGuardProxy *uiProxy = [[SpotiRustUIGuardProxy alloc] initWithInner:nil];
                objc_setAssociatedObject(self, kSpotiRustUIProxyKey, uiProxy, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
                [self setSpotiRustUIDelegate:uiProxy];
            }
            dispatch_async(dispatch_get_main_queue(), ^{
                spotirust_apply_window_bg_once();
            });
        }
        self.scrollView.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
        self.scrollView.bounces = NO;
        self.scrollView.alwaysBounceHorizontal = NO;
        self.scrollView.alwaysBounceVertical = NO;
        self.scrollView.showsHorizontalScrollIndicator = NO;
        if (self.scrollView.pinchGestureRecognizer) {
            self.scrollView.pinchGestureRecognizer.enabled = NO;
        }
        self.opaque = NO;
        self.backgroundColor = bg;
        self.scrollView.backgroundColor = bg;
        if (@available(iOS 15.0, *)) {
            self.underPageBackgroundColor = bg;
        }
    }
    return self;
}

@end

static NSString * _Nullable spotirust_extract_access_token(NSString * _Nullable urlStr) {
    if (!urlStr || urlStr.length == 0) {
        return nil;
    }
    NSString *queryPart = nil;
    NSRange hashRange = [urlStr rangeOfString:@"#"];
    if (hashRange.location != NSNotFound) {
        queryPart = [urlStr substringFromIndex:hashRange.location + 1];
    } else {
        NSRange qRange = [urlStr rangeOfString:@"?"];
        if (qRange.location != NSNotFound) {
            queryPart = [urlStr substringFromIndex:qRange.location + 1];
        }
    }
    if (!queryPart || queryPart.length == 0) {
        return nil;
    }

    NSArray<NSString *> *pairs = [queryPart componentsSeparatedByString:@"&"];
    for (NSString *pair in pairs) {
        NSRange eq = [pair rangeOfString:@"="];
        if (eq.location == NSNotFound) {
            continue;
        }
        NSString *key = [pair substringToIndex:eq.location];
        if ([key isEqualToString:@"access_token"]) {
            NSString *rawVal = [pair substringFromIndex:eq.location + 1];
            NSString *decoded = [rawVal stringByRemovingPercentEncoding];
            if (!decoded) {
                decoded = rawVal;
            }
            NSString *clean = [decoded stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
            if (clean.length >= 20) {
                return clean;
            }
        }
    }
    return nil;
}

static UIViewController * _Nullable spotirust_top_view_controller(void) {
    UIWindow *keyWindow = nil;
    NSSet<UIScene *> *scenes = UIApplication.sharedApplication.connectedScenes;
    for (UIScene *scene in scenes) {
        if (![scene isKindOfClass:[UIWindowScene class]]) {
            continue;
        }
        UIWindowScene *ws = (UIWindowScene *)scene;
        for (UIWindow *w in ws.windows) {
            if (w.isKeyWindow && w.rootViewController != nil) {
                keyWindow = w;
                break;
            }
        }
        if (keyWindow != nil && ws.activationState == UISceneActivationStateForegroundActive) {
            break;
        }
    }
    if (!keyWindow) {
        for (UIScene *scene in scenes) {
            if (![scene isKindOfClass:[UIWindowScene class]]) {
                continue;
            }
            UIWindowScene *ws = (UIWindowScene *)scene;
            for (UIWindow *w in ws.windows) {
                if (!w.isHidden && w.rootViewController != nil) {
                    keyWindow = w;
                    break;
                }
            }
            if (keyWindow != nil) {
                break;
            }
        }
    }

    UIViewController *top = keyWindow.rootViewController;
    while (top.presentedViewController != nil && !top.presentedViewController.isBeingDismissed) {
        top = top.presentedViewController;
    }
    return top;
}

@interface SpotiRustAuthViewController : UIViewController <WKNavigationDelegate, WKUIDelegate, UIAdaptivePresentationControllerDelegate>
@property (nonatomic, strong) WKWebView *webView;
@property (nonatomic, strong) UIActivityIndicatorView *spinner;
@property (nonatomic, copy) NSString *initialURL;
@property (nonatomic, assign) int mode;
@property (nonatomic, assign) int timeoutSecs;
@property (nonatomic, strong) NSTimer *pollTimer;
@property (nonatomic, strong) NSTimer *timeoutTimer;
@property (nonatomic, assign) BOOL finished;
@property (nonatomic, copy) void (^completion)(NSString * _Nullable token);
@end

@implementation SpotiRustAuthViewController

- (instancetype)initWithURL:(NSString *)url
                       mode:(int)mode
                timeoutSecs:(int)timeoutSecs
                 completion:(void (^)(NSString * _Nullable token))completion {
    self = [super initWithNibName:nil bundle:nil];
    if (self) {
        _initialURL = [url copy];
        _mode = mode;
        _timeoutSecs = timeoutSecs > 10 ? timeoutSecs : 240;
        _completion = [completion copy];
        _finished = NO;
    }
    return self;
}

- (void)viewDidLoad {
    [super viewDidLoad];

    self.view.backgroundColor = [UIColor colorWithRed:0.07 green:0.07 blue:0.07 alpha:1.0];
    self.title = (self.mode == 0) ? @"Вход в Spotify" : @"Вход в Яндекс Музыку";

    UIBarButtonItem *closeBtn = [[UIBarButtonItem alloc]
        initWithTitle:@"Закрыть"
                style:UIBarButtonItemStyleDone
               target:self
               action:@selector(onCloseTapped)];
    closeBtn.tintColor = (self.mode == 0)
        ? [UIColor colorWithRed:0.114 green:0.725 blue:0.329 alpha:1.0]
        : [UIColor colorWithRed:1.0 green:0.80 blue:0.0 alpha:1.0];
    self.navigationItem.rightBarButtonItem = closeBtn;

    self.spinner = [[UIActivityIndicatorView alloc] initWithActivityIndicatorStyle:UIActivityIndicatorViewStyleMedium];
    self.spinner.color = [UIColor whiteColor];
    self.spinner.hidesWhenStopped = YES;
    self.navigationItem.leftBarButtonItem = [[UIBarButtonItem alloc] initWithCustomView:self.spinner];

    WKWebViewConfiguration *config = [[WKWebViewConfiguration alloc] init];
    // Isolated session store so fresh sign-in never gets stuck on stale/logged-out cookies.
    config.websiteDataStore = [WKWebsiteDataStore nonPersistentDataStore];
    config.allowsInlineMediaPlayback = YES;
    if (@available(iOS 14.0, *)) {
        config.defaultWebpagePreferences.allowsContentJavaScript = YES;
    }

    self.webView = [[WKWebView alloc] initWithFrame:CGRectZero configuration:config];
    self.webView.translatesAutoresizingMaskIntoConstraints = NO;
    self.webView.navigationDelegate = self;
    self.webView.UIDelegate = self;
    self.webView.opaque = NO;
    self.webView.backgroundColor = self.view.backgroundColor;
    self.webView.scrollView.backgroundColor = self.view.backgroundColor;
    // Standard Mobile Safari UA prevents OAuth providers from blocking embedded WebViews.
    self.webView.customUserAgent = @"Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";

    [self.view addSubview:self.webView];
    [NSLayoutConstraint activateConstraints:@[
        [self.webView.topAnchor constraintEqualToAnchor:self.view.safeAreaLayoutGuide.topAnchor],
        [self.webView.leadingAnchor constraintEqualToAnchor:self.view.leadingAnchor],
        [self.webView.trailingAnchor constraintEqualToAnchor:self.view.trailingAnchor],
        [self.webView.bottomAnchor constraintEqualToAnchor:self.view.bottomAnchor],
    ]];

    NSURL *targetURL = [NSURL URLWithString:self.initialURL];
    if (targetURL) {
        [self.spinner startAnimating];
        [self.webView loadRequest:[NSURLRequest requestWithURL:targetURL]];
    }

    __weak typeof(self) weakSelf = self;
    self.pollTimer = [NSTimer scheduledTimerWithTimeInterval:0.6 repeats:YES block:^(NSTimer * _Nonnull timer) {
        __strong typeof(weakSelf) strongSelf = weakSelf;
        if (!strongSelf || strongSelf.finished) {
            [timer invalidate];
            return;
        }
        [strongSelf pollForToken];
    }];

    self.timeoutTimer = [NSTimer scheduledTimerWithTimeInterval:(NSTimeInterval)self.timeoutSecs repeats:NO block:^(NSTimer * _Nonnull timer) {
        __strong typeof(weakSelf) strongSelf = weakSelf;
        if (strongSelf && !strongSelf.finished) {
            [strongSelf finishWithToken:nil dismissModal:YES];
        }
    }];
}

- (void)dealloc {
    [self.pollTimer invalidate];
    [self.timeoutTimer invalidate];
    if (!self.finished && self.completion) {
        self.finished = YES;
        void (^cb)(NSString * _Nullable) = self.completion;
        self.completion = nil;
        cb(nil);
    }
}

- (void)onCloseTapped {
    [self finishWithToken:nil dismissModal:YES];
}

- (void)presentationControllerDidDismiss:(UIPresentationController *)presentationController {
    [self finishWithToken:nil dismissModal:NO];
}

- (void)finishWithToken:(NSString * _Nullable)token dismissModal:(BOOL)dismissModal {
    if (self.finished) {
        return;
    }
    self.finished = YES;

    [self.pollTimer invalidate];
    self.pollTimer = nil;
    [self.timeoutTimer invalidate];
    self.timeoutTimer = nil;

    self.webView.navigationDelegate = nil;
    self.webView.UIDelegate = nil;
    [self.webView stopLoading];

    void (^cb)(NSString * _Nullable) = self.completion;
    self.completion = nil;

    if (dismissModal && self.presentingViewController != nil) {
        [self.presentingViewController dismissViewControllerAnimated:YES completion:^{
            if (cb) {
                cb(token);
            }
        }];
    } else {
        if (cb) {
            cb(token);
        }
    }
}

- (void)pollForToken {
    if (self.finished) {
        return;
    }
    if (self.mode == 0) {
        __weak typeof(self) weakSelf = self;
        [self.webView.configuration.websiteDataStore.httpCookieStore getAllCookies:^(NSArray<NSHTTPCookie *> * _Nonnull cookies) {
            __strong typeof(weakSelf) strongSelf = weakSelf;
            if (!strongSelf || strongSelf.finished) {
                return;
            }
            for (NSHTTPCookie *cookie in cookies) {
                if ([cookie.name isEqualToString:@"sp_dc"]) {
                    NSString *domain = cookie.domain.lowercaseString ?: @"";
                    NSString *val = [cookie.value stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
                    if ([domain containsString:@"spotify.com"] && val.length >= 20) {
                        [strongSelf finishWithToken:val dismissModal:YES];
                        return;
                    }
                }
            }
        }];
    } else {
        NSString *currentURL = self.webView.URL.absoluteString;
        NSString *tok = spotirust_extract_access_token(currentURL);
        if (tok) {
            [self finishWithToken:tok dismissModal:YES];
            return;
        }
        __weak typeof(self) weakSelf = self;
        [self.webView evaluateJavaScript:@"window.location.href" completionHandler:^(id _Nullable result, NSError * _Nullable error) {
            __strong typeof(weakSelf) strongSelf = weakSelf;
            if (!strongSelf || strongSelf.finished || error != nil) {
                return;
            }
            if ([result isKindOfClass:[NSString class]]) {
                NSString *jsTok = spotirust_extract_access_token((NSString *)result);
                if (jsTok) {
                    [strongSelf finishWithToken:jsTok dismissModal:YES];
                }
            }
        }];
    }
}

// MARK: - WKNavigationDelegate

- (void)webView:(WKWebView *)webView
decidePolicyForNavigationAction:(WKNavigationAction *)navigationAction
                decisionHandler:(void (^)(WKNavigationActionPolicy))decisionHandler {
    NSURL *reqURL = navigationAction.request.URL;
    if (self.mode == 1) {
        NSString *urlStr = reqURL.absoluteString;
        NSString *tok = spotirust_extract_access_token(urlStr);
        if (tok) {
            decisionHandler(WKNavigationActionPolicyCancel);
            [self finishWithToken:tok dismissModal:YES];
            return;
        }
    }
    // Prevent installed Spotify / Yandex apps from hijacking login via custom URL schemes
    NSString *scheme = reqURL.scheme.lowercaseString;
    if (scheme.length > 0 &&
        ![scheme isEqualToString:@"http"] &&
        ![scheme isEqualToString:@"https"] &&
        ![scheme isEqualToString:@"about"] &&
        ![scheme isEqualToString:@"data"] &&
        ![scheme isEqualToString:@"blob"]) {
        decisionHandler(WKNavigationActionPolicyCancel);
        return;
    }
    decisionHandler(WKNavigationActionPolicyAllow);
}

- (void)webView:(WKWebView *)webView didStartProvisionalNavigation:(WKNavigation *)navigation {
    [self.spinner startAnimating];
}

- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    [self.spinner stopAnimating];
    [self pollForToken];
}

- (void)webView:(WKWebView *)webView didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self.spinner stopAnimating];
}

- (void)webView:(WKWebView *)webView didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self.spinner stopAnimating];
}

// MARK: - WKUIDelegate (keep target="_blank" OAuth popups inside the same WebView)

- (WKWebView *)webView:(WKWebView *)webView
createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
           forNavigationAction:(WKNavigationAction *)navigationAction
                windowFeatures:(WKWindowFeatures *)windowFeatures {
    if (navigationAction.targetFrame == nil && navigationAction.request.URL != nil) {
        [webView loadRequest:navigationAction.request];
    }
    return nil;
}

@end

// MARK: - C FFI exported to Rust

char * _Nullable spotirust_ios_auth_capture(const char *url_utf8, int mode, int timeout_secs) {
    if (url_utf8 == NULL) {
        return NULL;
    }
    // Must be called from a background thread (spawn_blocking in Rust) so we don't deadlock main UI queue.
    if ([NSThread isMainThread]) {
        return NULL;
    }

    NSString *urlString = [NSString stringWithUTF8String:url_utf8];
    if (!urlString) {
        return NULL;
    }

    dispatch_semaphore_t sem = dispatch_semaphore_create(0);
    __block char *captured = NULL;

    dispatch_async(dispatch_get_main_queue(), ^{
        UIViewController *presenter = spotirust_top_view_controller();
        if (!presenter) {
            dispatch_semaphore_signal(sem);
            return;
        }

        SpotiRustAuthViewController *authVC = [[SpotiRustAuthViewController alloc]
            initWithURL:urlString
                   mode:mode
            timeoutSecs:timeout_secs
             completion:^(NSString * _Nullable token) {
                 if (token && token.length > 0) {
                     const char *utf8 = [token UTF8String];
                     if (utf8) {
                         captured = strdup(utf8);
                     }
                 }
                 dispatch_semaphore_signal(sem);
             }];

        UINavigationController *nav = [[UINavigationController alloc] initWithRootViewController:authVC];
        nav.modalPresentationStyle = UIModalPresentationPageSheet;
        nav.overrideUserInterfaceStyle = UIUserInterfaceStyleDark;
        nav.presentationController.delegate = authVC;

        UINavigationBarAppearance *appearance = [[UINavigationBarAppearance alloc] init];
        [appearance configureWithOpaqueBackground];
        appearance.backgroundColor = [UIColor colorWithRed:0.07 green:0.07 blue:0.07 alpha:1.0];
        appearance.titleTextAttributes = @{ NSForegroundColorAttributeName: [UIColor whiteColor] };
        nav.navigationBar.standardAppearance = appearance;
        nav.navigationBar.scrollEdgeAppearance = appearance;

        [presenter presentViewController:nav animated:YES completion:nil];
    });

    int64_t waitSecs = (timeout_secs > 10 ? (int64_t)timeout_secs : 240) + 15;
    dispatch_time_t waitUntil = dispatch_time(DISPATCH_TIME_NOW, waitSecs * NSEC_PER_SEC);
    dispatch_semaphore_wait(sem, waitUntil);

    return captured;
}

void spotirust_ios_free_str(char * _Nullable ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}
