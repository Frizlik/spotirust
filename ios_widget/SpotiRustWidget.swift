import AppIntents
import Foundation
import SwiftUI
import UIKit
import WidgetKit

// MARK: - Shared App Group Store (`group.com.spotirust.shared`)

enum SpotiRustShared {
    static let appGroupId = "group.com.spotirust.shared"
    static let commandNotification = "com.spotirust.widget.command" as CFString

    static var containerURL: URL? {
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroupId)
    }

    static func loadState() -> SpotiRustWidgetState {
        guard let dir = containerURL else { return .placeholder }
        let file = dir.appendingPathComponent("widget_state.json")
        guard let data = try? Data(contentsOf: file),
              let decoded = try? JSONDecoder().decode(SpotiRustWidgetState.self, from: data)
        else {
            return .placeholder
        }
        return decoded
    }

    static func loadImage(named filename: String?) -> UIImage? {
        guard let filename, !filename.isEmpty, let dir = containerURL else { return nil }
        let file = dir.appendingPathComponent(filename)
        guard let data = try? Data(contentsOf: file) else { return nil }
        return UIImage(data: data)
    }

    static func sendCommand(_ action: String) {
        if let dir = containerURL {
            let cmdFile = dir.appendingPathComponent("widget_command.json")
            let payload: [String: Any] = [
                "action": action,
                "ts": Date().timeIntervalSince1970
            ]
            if let data = try? JSONSerialization.data(withJSONObject: payload) {
                try? data.write(to: cmdFile, options: .atomic)
            }
        }
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        CFNotificationCenterPostNotification(center, CFNotificationName(commandNotification), nil, nil, true)
    }
}

struct SpotiRustRecentEntry: Codable, Hashable, Identifiable {
    let id: String
    let title: String
    let subtitle: String
    let coverFile: String?
    let kind: String

    enum CodingKeys: String, CodingKey {
        case id, title, subtitle, kind
        case coverFile = "cover_file"
    }
}

struct SpotiRustWidgetState: Codable {
    let title: String
    let artist: String
    let album: String
    let isPlaying: Bool
    let accentHex: String
    let coverFile: String?
    let recent: [SpotiRustRecentEntry]

    enum CodingKeys: String, CodingKey {
        case title, artist, album, recent
        case isPlaying = "is_playing"
        case accentHex = "accent_hex"
        case coverFile = "cover_file"
    }

    static let placeholder = SpotiRustWidgetState(
        title: "SpotiRust",
        artist: "Выбери трек",
        album: "",
        isPlaying: false,
        accentHex: "#1DB954",
        coverFile: nil,
        recent: []
    )
}

// MARK: - Interactive Playback AppIntent (iOS 17+)

@available(iOS 17.0, *)
struct SpotiRustControlIntent: AppIntent {
    static var title: LocalizedStringResource = "Управление воспроизведением SpotiRust"
    static var description = IntentDescription("Переключает Play/Pause, следующий или предыдущий трек в SpotiRust.")

    @Parameter(title: "Action")
    var action: String

    init() {
        self.action = "playpause"
    }

    init(action: String) {
        self.action = action
    }

    func perform() async throws -> some IntentResult {
        if action == "playpause", let dir = SpotiRustShared.containerURL {
            let stateFile = dir.appendingPathComponent("widget_state.json")
            if let data = try? Data(contentsOf: stateFile),
               var json = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
                let cur = (json["is_playing"] as? Bool) ?? false
                json["is_playing"] = !cur
                if let updated = try? JSONSerialization.data(withJSONObject: json) {
                    try? updated.write(to: stateFile, options: .atomic)
                }
            }
        }
        SpotiRustShared.sendCommand(action)
        WidgetCenter.shared.reloadAllTimelines()
        return .result()
    }
}

// MARK: - Timeline Provider

struct SpotiRustEntry: TimelineEntry {
    let date: Date
    let state: SpotiRustWidgetState
}

struct SpotiRustProvider: TimelineProvider {
    func placeholder(in context: Context) -> SpotiRustEntry {
        SpotiRustEntry(date: Date(), state: .placeholder)
    }

    func getSnapshot(in context: Context, completion: @escaping (SpotiRustEntry) -> Void) {
        completion(SpotiRustEntry(date: Date(), state: SpotiRustShared.loadState()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<SpotiRustEntry>) -> Void) {
        let now = Date()
        let entry = SpotiRustEntry(date: now, state: SpotiRustShared.loadState())
        let nextRefresh = Calendar.current.date(byAdding: .minute, value: 5, to: now) ?? now.addingTimeInterval(300)
        completion(Timeline(entries: [entry], policy: .after(nextRefresh)))
    }
}

// MARK: - Color & Cover Art Helpers

extension Color {
    init(hex: String) {
        let cleaned = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        var int: UInt64 = 0
        Scanner(string: cleaned).scanHexInt64(&int)
        let r, g, b: Double
        if cleaned.count == 6 {
            r = Double((int >> 16) & 0xFF) / 255.0
            g = Double((int >> 8) & 0xFF) / 255.0
            b = Double(int & 0xFF) / 255.0
        } else {
            r = 0.114; g = 0.725; b = 0.329
        }
        self.init(red: r, green: g, blue: b)
    }
}

struct ArtworkThumb: View {
    let file: String?
    let cornerRadius: CGFloat
    let fallbackColor: Color

    var body: some View {
        if let uiImg = SpotiRustShared.loadImage(named: file) {
            Image(uiImage: uiImg)
                .resizable()
                .aspectRatio(contentMode: .fill)
                .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
        } else {
            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [fallbackColor.opacity(0.95), Color(red: 0.12, green: 0.12, blue: 0.14)],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )
                .overlay(
                    Image(systemName: "music.note")
                        .font(.system(size: 20, weight: .bold))
                        .foregroundStyle(.white.opacity(0.88))
                )
        }
    }
}

struct WidgetGradientBackground: ViewModifier {
    let colors: [Color]

    func body(content: Content) -> some View {
        let gradient = LinearGradient(
            colors: colors,
            startPoint: .topLeading,
            endPoint: .bottomTrailing
        )
        if #available(iOS 17.0, *) {
            content.containerBackground(for: .widget) { gradient }
        } else {
            content.padding(12).background(gradient)
        }
    }
}

// MARK: - Now Playing Widget Views (Small / Medium / Large in Apple Music Style)

struct NowPlayingWidgetView: View {
    @Environment(\.widgetFamily) var family
    let entry: SpotiRustEntry

    private var accent: Color { Color(hex: entry.state.accentHex) }

    var body: some View {
        Group {
            switch family {
            case .systemSmall:
                smallView
            case .systemLarge:
                largeView
            default:
                mediumView
            }
        }
        .widgetURL(URL(string: "spotirust://open"))
        .modifier(
            WidgetGradientBackground(colors: [
                accent.opacity(0.92),
                accent.opacity(0.45),
                Color(red: 0.08, green: 0.08, blue: 0.09)
            ])
        )
    }

    // Small (2x2) — «Сейчас играет»
    private var smallView: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top) {
                ArtworkThumb(file: entry.state.coverFile, cornerRadius: 12, fallbackColor: accent)
                    .frame(width: 68, height: 68)
                    .shadow(color: .black.opacity(0.42), radius: 8, x: 0, y: 4)
                Spacer(minLength: 4)
                playPauseButton(size: 32, iconSize: 13)
            }
            Spacer(minLength: 2)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.state.title)
                    .font(.system(size: 14, weight: .bold))
                    .foregroundStyle(.white)
                    .lineLimit(1)
                Text(entry.state.artist)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(.white.opacity(0.78))
                    .lineLimit(1)
            }
        }
        .padding(2)
    }

    // Medium (4x2) — «Плеер»
    private var mediumView: some View {
        HStack(spacing: 14) {
            ArtworkThumb(file: entry.state.coverFile, cornerRadius: 14, fallbackColor: accent)
                .frame(width: 112, height: 112)
                .shadow(color: .black.opacity(0.45), radius: 10, x: 0, y: 5)

            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text(entry.state.isPlaying ? "СЕЙЧАС ИГРАЕТ" : "SPOTIRUST")
                        .font(.system(size: 10, weight: .bold))
                        .tracking(0.8)
                        .foregroundStyle(.white.opacity(0.7))
                    Spacer()
                    Image(systemName: "waveform")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(.white.opacity(0.85))
                }

                Text(entry.state.title)
                    .font(.system(size: 16, weight: .bold))
                    .foregroundStyle(.white)
                    .lineLimit(1)

                Text(entry.state.artist)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(.white.opacity(0.8))
                    .lineLimit(1)

                Spacer(minLength: 2)

                HStack(spacing: 18) {
                    controlButton(action: "prev", systemName: "backward.fill", size: 32, iconSize: 13)
                    playPauseButton(size: 38, iconSize: 15)
                    controlButton(action: "next", systemName: "forward.fill", size: 32, iconSize: 13)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(2)
    }

    // Large (4x4) — «Медиатека / Недавние»
    private var largeView: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 12) {
                ArtworkThumb(file: entry.state.coverFile, cornerRadius: 12, fallbackColor: accent)
                    .frame(width: 68, height: 68)
                    .shadow(color: .black.opacity(0.4), radius: 8, x: 0, y: 4)
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.state.title)
                        .font(.system(size: 16, weight: .bold))
                        .foregroundStyle(.white)
                        .lineLimit(1)
                    Text(entry.state.artist)
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(.white.opacity(0.78))
                        .lineLimit(1)
                    HStack(spacing: 14) {
                        controlButton(action: "prev", systemName: "backward.fill", size: 28, iconSize: 11)
                        playPauseButton(size: 32, iconSize: 13)
                        controlButton(action: "next", systemName: "forward.fill", size: 28, iconSize: 11)
                    }
                    .padding(.top, 4)
                }
                Spacer(minLength: 0)
            }

            Text("Недавние")
                .font(.system(size: 12, weight: .bold))
                .foregroundStyle(.white.opacity(0.75))

            let items = Array(entry.state.recent.prefix(4))
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                ForEach(Array(items.enumerated()), id: \.offset) { idx, item in
                    Link(destination: URL(string: "spotirust://recent/\(idx)")!) {
                        HStack(spacing: 8) {
                            ArtworkThumb(file: item.coverFile, cornerRadius: 8, fallbackColor: accent)
                                .frame(width: 48, height: 48)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.title)
                                    .font(.system(size: 12, weight: .bold))
                                    .foregroundStyle(.white)
                                    .lineLimit(2)
                                Text(item.subtitle)
                                    .font(.system(size: 10, weight: .medium))
                                    .foregroundStyle(.white.opacity(0.7))
                                    .lineLimit(1)
                            }
                            Spacer(minLength: 0)
                        }
                        .padding(6)
                        .background(Color.black.opacity(0.24))
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(2)
    }

    @ViewBuilder
    private func playPauseButton(size: CGFloat, iconSize: CGFloat) -> some View {
        let icon = entry.state.isPlaying ? "pause.fill" : "play.fill"
        if #available(iOS 17.0, *) {
            Button(intent: SpotiRustControlIntent(action: "playpause")) {
                ZStack {
                    Circle().fill(Color.white)
                    Image(systemName: icon)
                        .font(.system(size: iconSize, weight: .bold))
                        .foregroundStyle(.black)
                }
                .frame(width: size, height: size)
            }
            .buttonStyle(.plain)
        } else {
            Link(destination: URL(string: "spotirust://playpause")!) {
                ZStack {
                    Circle().fill(Color.white)
                    Image(systemName: icon)
                        .font(.system(size: iconSize, weight: .bold))
                        .foregroundStyle(.black)
                }
                .frame(width: size, height: size)
            }
        }
    }

    @ViewBuilder
    private func controlButton(action: String, systemName: String, size: CGFloat, iconSize: CGFloat) -> some View {
        if #available(iOS 17.0, *) {
            Button(intent: SpotiRustControlIntent(action: action)) {
                ZStack {
                    Circle().fill(Color.white.opacity(0.18))
                    Image(systemName: systemName)
                        .font(.system(size: iconSize, weight: .bold))
                        .foregroundStyle(.white)
                }
                .frame(width: size, height: size)
            }
            .buttonStyle(.plain)
        } else {
            Link(destination: URL(string: "spotirust://\(action)")!) {
                ZStack {
                    Circle().fill(Color.white.opacity(0.18))
                    Image(systemName: systemName)
                        .font(.system(size: iconSize, weight: .bold))
                        .foregroundStyle(.white)
                }
                .frame(width: size, height: size)
            }
        }
    }
}

// MARK: - Recent Row Medium Widget («Недавние» — 4 мини-обложки в ряд)

struct RecentRowWidgetView: View {
    let entry: SpotiRustEntry
    private var accent: Color { Color(hex: entry.state.accentHex) }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Недавние в SpotiRust")
                    .font(.system(size: 13, weight: .bold))
                    .foregroundStyle(.white)
                Spacer()
                Text(entry.state.title)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.white.opacity(0.75))
                    .lineLimit(1)
            }

            let items = Array(entry.state.recent.prefix(4))
            HStack(spacing: 10) {
                ForEach(Array(items.enumerated()), id: \.offset) { idx, item in
                    Link(destination: URL(string: "spotirust://recent/\(idx)")!) {
                        VStack(alignment: .leading, spacing: 4) {
                            ArtworkThumb(file: item.coverFile, cornerRadius: 10, fallbackColor: accent)
                                .frame(maxWidth: .infinity)
                                .aspectRatio(1, contentMode: .fit)
                                .shadow(color: .black.opacity(0.35), radius: 5, x: 0, y: 3)
                            Text(item.title)
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundStyle(.white)
                                .lineLimit(1)
                        }
                    }
                }
            }
        }
        .padding(2)
        .widgetURL(URL(string: "spotirust://open"))
        .modifier(
            WidgetGradientBackground(colors: [
                accent.opacity(0.85),
                Color(red: 0.09, green: 0.09, blue: 0.10)
            ])
        )
    }
}

// MARK: - Widget Configurations & Bundle

struct SpotiRustNowPlayingWidget: Widget {
    let kind: String = "SpotiRustNowPlayingWidget"

    var body: some WidgetConfiguration {
        StaticConfiguration(kind: kind, provider: SpotiRustProvider()) { entry in
            NowPlayingWidgetView(entry: entry)
        }
        .configurationDisplayName("Сейчас играет")
        .description("Управление воспроизведением и недавние треки SpotiRust в стиле Apple Music.")
        .supportedFamilies([.systemSmall, .systemMedium, .systemLarge])
    }
}

struct SpotiRustRecentWidget: Widget {
    let kind: String = "SpotiRustRecentWidget"

    var body: some WidgetConfiguration {
        StaticConfiguration(kind: kind, provider: SpotiRustProvider()) { entry in
            RecentRowWidgetView(entry: entry)
        }
        .configurationDisplayName("Недавние")
        .description("Быстрый доступ к 4 последним альбомам и плейлистам SpotiRust.")
        .supportedFamilies([.systemMedium])
    }
}

@main
struct SpotiRustWidgetBundle: WidgetBundle {
    var body: some Widget {
        SpotiRustNowPlayingWidget()
        SpotiRustRecentWidget()
    }
}
