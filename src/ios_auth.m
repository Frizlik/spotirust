// Native iOS in-app WKWebView authentication sheet for SpotiRust.
// Automatically captures:
//   mode == 0 (Spotify): HttpOnly cookie `sp_dc` from WKHTTPCookieStore
//   mode == 1 (Yandex):  OAuth `access_token` from redirect URL / location.hash

#import <AVFoundation/AVFoundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <MediaPlayer/MediaPlayer.h>
#import <UIKit/UIKit.h>
#import <WebKit/WebKit.h>
#import <objc/runtime.h>
#import <stdlib.h>
#import <string.h>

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
static AVAudioPlayer *gSilentKeepAlivePlayer = nil;
static NSData *gSilentKeepAliveWavData = nil;
static BOOL gNativeKeepAliveActive = NO;
static uint64_t gNativeKeepAliveGen = 0;
static CFAbsoluteTime gLastTrackStartTime = 0;

static void spotirust_activate_playback_session(BOOL forceReactivate);
static void spotirust_ios_apply_now_playing_main(void);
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

// Генерируем 1.8с 16-bit mono 8000 Hz PCM WAV (нулевые сэмплы = полная тишина при volume=1.0).
// Нативный AVAudioPlayer работает в host-процессе независимо от WKWebView d0,
// поэтому AVAudioSession и MPNowPlayingInfoCenter НЕ падают в «Нет аудио» во время d0.pause()/d0.load()!
static NSData *spotirust_silent_wav_data(void) {
    if (gSilentKeepAliveWavData) return gSilentKeepAliveWavData;
    const uint32_t sampleRate = 8000;
    const uint16_t channels = 1;
    const uint16_t bitsPerSample = 16;
    const uint32_t numSamples = 14400; // 1.8 сек тишины
    const uint32_t dataSize = numSamples * channels * (bitsPerSample / 8);
    const uint32_t totalLen = 44 + dataSize;
    NSMutableData *buf = [NSMutableData dataWithLength:totalLen];
    uint8_t *b = (uint8_t *)buf.mutableBytes;
    memcpy(b + 0, "RIFF", 4);
    uint32_t chunkSize = 36 + dataSize;
    memcpy(b + 4, &chunkSize, 4);
    memcpy(b + 8, "WAVE", 4);
    memcpy(b + 12, "fmt ", 4);
    uint32_t subchunk1 = 16;
    uint16_t audioFmt = 1;
    uint32_t byteRate = sampleRate * channels * (bitsPerSample / 8);
    uint16_t blockAlign = channels * (bitsPerSample / 8);
    memcpy(b + 16, &subchunk1, 4);
    memcpy(b + 20, &audioFmt, 2);
    memcpy(b + 22, &channels, 2);
    memcpy(b + 24, &sampleRate, 4);
    memcpy(b + 28, &byteRate, 4);
    memcpy(b + 32, &blockAlign, 2);
    memcpy(b + 34, &bitsPerSample, 2);
    memcpy(b + 36, "data", 4);
    memcpy(b + 40, &dataSize, 4);
    gSilentKeepAliveWavData = [buf copy];
    return gSilentKeepAliveWavData;
}

static void spotirust_ios_start_native_keep_alive_main(NSString * _Nullable reason) {
    // Тихий AVAudioPlayer-якорь нужен ТОЛЬКО в фоне во время сетевого resolve до старта d0.load().
    // В foreground (UIApplicationStateActive) не запускаем конкурирующий AVAudioPlayer в host-процессе,
    // чтобы не мешать выводу звука WKWebView (отдельный GPU/Media XPC-процесс).
    if ([UIApplication sharedApplication].applicationState == UIApplicationStateActive) {
        return;
    }
    if (!gAudioSessionActivatedOnce) {
        spotirust_activate_playback_session(YES);
    }
    if (!gSilentKeepAlivePlayer) {
        NSError *err = nil;
        AVAudioPlayer *p = [[AVAudioPlayer alloc] initWithData:spotirust_silent_wav_data() error:&err];
        if (p && !err) {
            p.numberOfLoops = -1;
            p.volume = 0.01;
            [p prepareToPlay];
            gSilentKeepAlivePlayer = p;
        } else {
            NSLog(@"[KeepAlive] AVAudioPlayer init error: %@", err);
        }
    }
    if (gSilentKeepAlivePlayer) {
        gSilentKeepAlivePlayer.numberOfLoops = -1;
        gSilentKeepAlivePlayer.volume = 0.01;
        if (!gSilentKeepAlivePlayer.isPlaying) {
            [gSilentKeepAlivePlayer play];
        }
    }
    gNativeKeepAliveActive = YES;
    uint64_t myGen = ++gNativeKeepAliveGen;
    NSLog(@"[KeepAlive] background AVAudioPlayer anchor active (reason=%@)", reason ?: @"switch");
    // Страховочное автоотключение через 20с, чтобы якорь не работал бесконечно при фатальном сбое
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(20 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        if (gNativeKeepAliveGen == myGen && gNativeKeepAliveActive) {
            gNativeKeepAliveActive = NO;
            if (gSilentKeepAlivePlayer && gSilentKeepAlivePlayer.isPlaying) {
                [gSilentKeepAlivePlayer stop];
            }
        }
    });
}

static void spotirust_ios_stop_native_keep_alive_main(BOOL delayed) {
    if (!gNativeKeepAliveActive && (!gSilentKeepAlivePlayer || !gSilentKeepAlivePlayer.isPlaying)) {
        return;
    }
    if (delayed) {
        uint64_t myGen = gNativeKeepAliveGen;
        // 200ms перекрытия с уже играющим d0 гарантирует, что iOS никогда не увидит 0 активных аудиопотоков
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(200 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
            if (gNativeKeepAliveGen == myGen && !gSkipResolveInFlight) {
                gNativeKeepAliveActive = NO;
                if (gSilentKeepAlivePlayer && gSilentKeepAlivePlayer.isPlaying) {
                    [gSilentKeepAlivePlayer stop];
                }
            }
        });
    } else {
        gNativeKeepAliveGen++;
        gNativeKeepAliveActive = NO;
        if (gSilentKeepAlivePlayer && gSilentKeepAlivePlayer.isPlaying) {
            [gSilentKeepAlivePlayer stop];
        }
    }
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
                spotirust_ios_start_native_keep_alive_main(@"lock_prev");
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
                spotirust_ios_start_native_keep_alive_main(@"lock_next");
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
            spotirust_activate_playback_session(YES);
            spotirust_enqueue_media_event(@"play");
            return MPRemoteCommandHandlerStatusSuccess;
        }]];

        [rcc.pauseCommand removeTarget:nil];
        rcc.pauseCommand.enabled = YES;
        [gRemoteCommandTokens addObject:[rcc.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent * _Nonnull event) {
            (void)event;
            dispatch_async(dispatch_get_main_queue(), ^{
                gSkipResolveInFlight = NO;
                gTrackConfirmedPlaying = NO;
                gLastKnownPlaying = NO;
                spotirust_ios_stop_native_keep_alive_main(NO);
            });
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
                spotirust_enqueue_media_event([NSString stringWithFormat:@"seek:%.2f", posEv.positionTime]);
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
    info[MPNowPlayingInfoPropertyPlaybackRate] = playingNow ? @(1.0) : @(0.0);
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
                gLastTrackStartTime = CFAbsoluteTimeGetCurrent();
                // Очищаем устаревшие отложенные события os_pause/pause из очереди до старта нового трека,
                // чтобы они не прервали cur.play() с AbortError уже после переключения!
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
        spotirust_ios_stop_native_keep_alive_main(NO);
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
            spotirust_ios_stop_native_keep_alive_main(NO);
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
                spotirust_ios_stop_native_keep_alive_main(NO);
            }
            // Отправляем DeckPaused в Rust ТОЛЬКО при явной паузе пользователя (userPaused == 1)
            // и строго для актуального поколения gActiveMediaGen, чтобы d0.pause() при смене трека
            // никогда не сбрасывал новый трек в паузу!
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
        if (msgGen > 0 && (msgGen < gActiveMediaGen || (gIgnoreMediaGen > 0 && msgGen <= gIgnoreMediaGen))) {
            return;
        }
        NSString *reason = [dict[@"reason"] isKindOfClass:[NSString class]] ? dict[@"reason"] : @"js";
        gSkipResolveInFlight = YES;
        spotirust_ios_begin_bg_resolve_task_main();
        spotirust_ios_start_native_keep_alive_main(reason);
    } else if ([type isEqualToString:@"keepAliveStop"]) {
        if (msgGen > 0 && (msgGen < gActiveMediaGen || (gIgnoreMediaGen > 0 && msgGen <= gIgnoreMediaGen))) {
            return;
        }
        gSkipResolveInFlight = NO;
        spotirust_ios_stop_native_keep_alive_main(NO);
    } else if ([type isEqualToString:@"activateSession"]) {
        spotirust_activate_playback_session(YES);
    } else if ([type isEqualToString:@"beginBgTask"]) {
        if (msgGen > 0 && (msgGen < gActiveMediaGen || (gIgnoreMediaGen > 0 && msgGen <= gIgnoreMediaGen))) {
            return;
        }
        gLastTrackStartTime = CFAbsoluteTimeGetCurrent();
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
            spotirust_ios_stop_native_keep_alive_main(NO);
            spotirust_ios_schedule_bg_task_grace_end_main();
        }
    } else if ([type isEqualToString:@"haptic"]) {
        int style = [dict[@"style"] respondsToSelector:@selector(intValue)] ? [dict[@"style"] intValue] : 0;
        spotirust_ios_haptic(style);
    } else if ([type isEqualToString:@"log"]) {
        NSString *line = [dict[@"line"] isKindOfClass:[NSString class]] ? dict[@"line"] : nil;
        if (line.length > 0) {
            NSLog(@"%@", line);
        }
    }
}
@end

@interface WKWebView (SpotiRustAudio)
- (instancetype)initWithSpotiRustFrame:(CGRect)frame configuration:(WKWebViewConfiguration *)configuration;
@end

@implementation WKWebView (SpotiRustAudio)

+ (void)load {
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        // 1. Swizzle ONLY WKWebView initWithFrame:configuration:.
        //    NEVER reload WKWebView (breaks Dioxus 0.6 MutationState.templates) and NEVER
        //    mutate TaoUIView0 / call layoutIfNeeded during UIKit foreground transitions!
        Class wkClass = [WKWebView class];
        Method origMethod = class_getInstanceMethod(wkClass, @selector(initWithFrame:configuration:));
        Method swizMethod = class_getInstanceMethod(wkClass, @selector(initWithSpotiRustFrame:configuration:));
        if (origMethod && swizMethod) {
            method_exchangeImplementations(origMethod, swizMethod);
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
                            if (itype == AVAudioSessionInterruptionTypeBegan) {
                                // КРИТИЧНО: iOS присылает InterruptionBegan с AppWasSuspended / WasSuspendedKey
                                // при возврате приложения из фона — Apple явно предписывает ИГНОРИРОВАТЬ его,
                                // иначе трек самопроизвольно ставится на паузу при сворачивании/разворачивании!
                                NSNumber *wasSusp = note.userInfo[@"AVAudioSessionInterruptionWasSuspendedKey"];
                                NSNumber *reasonVal = nil;
                                if (@available(iOS 14.5, *)) {
                                    reasonVal = note.userInfo[AVAudioSessionInterruptionReasonKey];
                                }
                                UIApplicationState appState = [UIApplication sharedApplication].applicationState;
                                NSLog(@"[AudioSession] InterruptionBegan reason=%@ wasSusp=%@ appState=%ld",
                                      reasonVal ? [reasonVal stringValue] : @"none",
                                      wasSusp ? [wasSusp stringValue] : @"none",
                                      (long)appState);
                                if (wasSusp && wasSusp.boolValue) {
                                    return;
                                }
                                if (@available(iOS 14.5, *)) {
                                    if (reasonVal && (reasonVal.unsignedIntegerValue == AVAudioSessionInterruptionReasonAppWasSuspended
                                                      || reasonVal.unsignedIntegerValue == 2 /* BuiltInMicMuted */)) {
                                        return;
                                    }
                                }
                                // КРИТИЧНО: WKWebView воспроизводит <audio> в отдельном процессе GPUProcess.
                                // При старте трека в foreground (UIApplicationStateActive) активация аудио в GPUProcess
                                // может вызвать InterruptionBegan у host AVAudioSession — если в этот момент вызвать
                                // osInterruptPause(), мы сами убьём d0.play() с AbortError и повесим спиннер!
                                BOOL startingTrack = ((CFAbsoluteTimeGetCurrent() - gLastTrackStartTime) < 3.0) || !gTrackConfirmedPlaying;
                                if (appState == UIApplicationStateActive) {
                                    if (startingTrack) {
                                        NSLog(@"[AudioSession] ignoring self-interruption during active track start in foreground");
                                        return;
                                    }
                                    AVAudioSession *sess = [AVAudioSession sharedInstance];
                                    if (!sess.isOtherAudioPlaying && !sess.secondaryAudioShouldBeSilencedHint) {
                                        NSLog(@"[AudioSession] ignoring transient foreground interruption (otherAudio=0, silenceHint=0)");
                                        return;
                                    }
                                }
                                // Реальное внешнее прерывание (звонок / Siri / другое приложение):
                                // НЕ выставляем userPaused = true — используем osInterruptPause.
                                // НЕ дублируем доставку в gMediaEventQueue, если WKWebView доступен напрямую,
                                // иначе отложенный os_pause из Rust может прилететь уже ПОСЛЕ старта нового трека!
                                spotirust_ios_stop_native_keep_alive_main(NO);
                                WKWebView *wvBegan = gMainWebView;
                                if (wvBegan) {
                                    [wvBegan evaluateJavaScript:@"window.__spDeck?.osInterruptPause?.()" completionHandler:nil];
                                } else {
                                    spotirust_enqueue_media_event(@"os_pause");
                                }
                            } else if (itype == AVAudioSessionInterruptionTypeEnded) {
                                spotirust_drop_queued_media_events(@[@"os_pause"]);
                                spotirust_activate_playback_session(YES);
                                spotirust_ios_enforce_remote_commands_main(NO);
                                spotirust_ios_apply_now_playing_main();
                                if (gLastKnownPlaying) {
                                    spotirust_ios_begin_bg_resolve_task_main();
                                }
                                WKWebView *wvEnded = gMainWebView;
                                if (wvEnded) {
                                    [wvEnded evaluateJavaScript:@"window.__spDeck?.osInterruptResume?.()" completionHandler:nil];
                                }
                                // НЕ требуем AVAudioSessionInterruptionOptionShouldResume: JS osInterruptResume()
                                // строго проверяет userPaused === false && shouldBePlaying === true.
                                spotirust_enqueue_media_event(@"os_resume");
                                dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(350 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
                                    spotirust_activate_playback_session(YES);
                                    spotirust_ios_enforce_remote_commands_main(NO);
                                    spotirust_ios_apply_now_playing_main();
                                    if (gLastKnownPlaying) {
                                        WKWebView *wvRetry = gMainWebView;
                                        if (wvRetry) {
                                            [wvRetry evaluateJavaScript:@"window.__spDeck?.osInterruptResume?.()" completionHandler:nil];
                                        }
                                    }
                                });
                            }
                        }];
            [nc addObserverForName:UIApplicationDidBecomeActiveNotification
                            object:nil
                             queue:[NSOperationQueue mainQueue]
                        usingBlock:^(NSNotification * _Nonnull note) {
                            (void)note;
                            // Выносим чтение widget_command.json в фоновую очередь (не блокируем main thread).
                            dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
                                spotirust_ingest_widget_command_file();
                            });
                            // Отложенно (после завершения UIKit-перехода в Default RunLoop Mode):
                            // НЕ трогаем TaoUIView0, НЕ вызываем layoutIfNeeded/setNeedsDisplay/reload!
                            dispatch_async(dispatch_get_main_queue(), ^{
                                BOOL alreadyActivelyPlaying = (gTrackConfirmedPlaying && gLastKnownPlaying);
                                if (!alreadyActivelyPlaying) {
                                    if (!gAudioSessionActivatedOnce) {
                                        spotirust_activate_playback_session(YES);
                                    }
                                    spotirust_ios_enforce_remote_commands_main(NO);
                                    NSString *title = gNowPlayingInfo[MPMediaItemPropertyTitle];
                                    if (title && title.length > 0) {
                                        spotirust_ios_apply_now_playing_main();
                                    }
                                    // Проверяем локальный TCP listener 127.0.0.1 только когда музыка НЕ играет прямо сейчас,
                                    // чтобы не вызывать лишний пинг/фриз во время плавного возврата в foreground.
                                    spotirust_enqueue_media_event(@"app_active");
                                }
                                WKWebView *wv = gMainWebView;
                                if (wv) {
                                    [wv evaluateJavaScript:@"window.__spDeck?.onAppDidBecomeActive?.()" completionHandler:nil];
                                }
                            });
                        }];
            // Refresh MPNowPlayingInfoCenter on background transition so Dynamic Island shows artwork + wave
            // WITHOUT deactivating or re-configuring AVAudioSession (which would pause active WKWebView audio).
            void (^onBackgroundTransition)(NSNotification * _Nonnull) = ^(NSNotification * _Nonnull note) {
                (void)note;
                NSString *title = gNowPlayingInfo[MPMediaItemPropertyTitle];
                if (title && title.length > 0) {
                    spotirust_ios_apply_now_playing_main();
                    spotirust_ios_enforce_remote_commands_main(NO);
                    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(150 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
                        spotirust_ios_apply_now_playing_main();
                        spotirust_ios_enforce_remote_commands_main(NO);
                    });
                    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(350 * NSEC_PER_MSEC)), dispatch_get_main_queue(), ^{
                        spotirust_ios_apply_now_playing_main();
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
                            if (reasonVal && reasonVal.unsignedIntegerValue == AVAudioSessionRouteChangeReasonOldDeviceUnavailable) {
                                // Наушники отключены — штатно ставим воспроизведение на паузу
                                spotirust_enqueue_media_event(@"pause");
                            }
                            spotirust_ios_enforce_remote_commands_main(NO);
                            spotirust_ios_apply_now_playing_main();
                        }];
        });
    });
}

- (instancetype)initWithSpotiRustFrame:(CGRect)frame configuration:(WKWebViewConfiguration *)configuration {
    WKWebViewConfiguration *cfg = configuration ? configuration : [[WKWebViewConfiguration alloc] init];
    cfg.allowsInlineMediaPlayback = YES;
    cfg.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeNone;
    cfg.allowsAirPlayForMediaPlayback = YES;
    if (@available(iOS 15.0, *)) {
        cfg.allowsPictureInPictureMediaPlayback = YES;
    }
    if (cfg.websiteDataStore.isPersistent) {
        static SpotiRustBridgeHandler *sBridgeHandler = nil;
        static dispatch_once_t bridgeOnce;
        dispatch_once(&bridgeOnce, ^{
            sBridgeHandler = [[SpotiRustBridgeHandler alloc] init];
        });
        [cfg.userContentController removeScriptMessageHandlerForName:@"spBridge"];
        [cfg.userContentController addScriptMessageHandler:sBridgeHandler name:@"spBridge"];
    }
    self = [self initWithSpotiRustFrame:frame configuration:cfg];
    if (self) {
        UIColor *bg = spotirust_bg_color();
        // Фикс бага wry-0.45.0 (setAutoresizingMask:31 вызывается ДО initWithFrame:, из-за чего сбрасывается в 0):
        // задаём корректную маску ПОСЛЕ initWithFrame:, чтобы WKWebView всегда заполнял экран без ручного layoutIfNeeded!
        self.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
        if (cfg.websiteDataStore.isPersistent) {
            gMainWebView = self;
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
