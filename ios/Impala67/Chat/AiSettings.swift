import Foundation
import Security

/// API-Schlüssel der KI-Quellen: nur im Schlüsselbund dieses Geräts (nicht in den Kern-Einstellungen,
/// nicht in iCloud). Der Kern bekommt sie je Lauf über `AiOptions.providersJson` bzw. `aiListModelsWith`.
enum AiKeychain {
    private static let service = "org.impala67.ai-key"

    static func key(_ providerId: String) -> String? {
        var q = query(providerId)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    /// Leer = Schlüssel vom Gerät löschen.
    static func set(_ key: String, for providerId: String) {
        SecItemDelete(query(providerId) as CFDictionary)
        let k = key.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !k.isEmpty else { return }
        var q = query(providerId)
        q[kSecValueData as String] = Data(k.utf8)
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(q as CFDictionary, nil)
    }

    private static func query(_ id: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: id]
    }
}

/// Eine KI-Quelle (`settings.aiProviders[]`); `key` ist der wirksame Schlüssel: aus dem Schlüsselbund,
/// sonst ein von einem anderen Gerät mitsynchronisierter.
struct AiSource: Identifiable, Equatable {
    var id: String
    var name: String
    var base: String
    var key: String

    var label: String { name.isEmpty ? id : name }
}

/// KI-Einstellungen aus dem Kern (`aiProviders`, `aiProviderId`, `aiModel`, `thinkingEnabled`,
/// `thinkingLevel`, `alwaysSendTools`, `customInstructions`) plus Schlüssel aus dem Schlüsselbund.
/// Modell-Favoriten (`impala67FavModels`) bleiben wie in der PWA und `SettingsAi.swift` bewusst lokal.
/// Geschrieben wird nur über `updateSettings` – ohne Schlüssel (fehlendes `key` lässt einen vorhandenen im Kern unangetastet).
struct AiSettings: Equatable {
    var sources: [AiSource]
    var providerId: String
    var model: String
    var thinkingEnabled: Bool
    var thinkingLevel: String
    var alwaysSendTools: Bool
    var customInstructions: String
    /// Sync-Schlüssel für „Impala AI“ (Cloudflare-Worker).
    var syncKey: String

    /// Quellen zum Hinzufügen, zugleich die Voreinstellung.
    static let presets: [AiSource] = aiProviderPresets().map { AiSource(id: $0.id, name: $0.name, base: $0.base, key: "") }

    static func read(_ core: ImpalaCore) -> AiSettings {
        let s = core.storedSettings()
        let raw = (try? JSONSerialization.jsonObject(with: Data(core.settingsJson().utf8))) as? [String: Any]
        let rawLevel = (raw?["thinkingLevel"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let thinkingLevel = rawLevel.isEmpty ? "auto" : rawLevel
        var sources = s.providers.map {
            AiSource(id: $0.id, name: $0.name, base: $0.base, key: AiKeychain.key($0.id) ?? $0.key)
        }
        if sources.isEmpty {
            sources = presets.map { var p = $0; p.key = AiKeychain.key(p.id) ?? ""; return p }
        }
        return AiSettings(
            sources: sources,
            providerId: s.providerId,
            model: s.model,
            thinkingEnabled: s.thinkingEnabled,
            thinkingLevel: thinkingLevel,
            alwaysSendTools: s.alwaysSendTools,
            customInstructions: s.customInstructions,
            syncKey: s.cfSyncKey
        )
    }

    /// Effektive Denkaufwand-Stufe (`"auto"`, `"reduced"`, `"off"`), passend zu `thinkingEnabled` im Kern.
    var thinkingMode: String {
        if thinkingEnabled { return "auto" }
        return thinkingLevel == "off" ? "off" : "reduced"
    }

    var activeId: String { providerId.isEmpty ? sources.first?.id ?? "" : providerId }

    func name(of providerId: String) -> String { sources.first { $0.id == providerId }?.label ?? providerId }

    /// Wie `currentModelLabel` in render.js.
    var label: String {
        let name = sources.first { $0.id == activeId }?.label
        if model.isEmpty { return "Kein Modell" }
        if model == "impala-ai" { return name ?? "Impala AI" }
        return (name.map { "\($0) · " } ?? "") + model
    }

    /// Quellen samt Schlüssel (nur an den Kern, nie gespeichert).
    var providersJson: String {
        let list = sources.map { ["id": $0.id, "name": $0.name, "base": $0.base, "key": $0.key] }
        let data = (try? JSONSerialization.data(withJSONObject: list)) ?? Data("[]".utf8)
        return String(decoding: data, as: UTF8.self)
    }

    // MARK: Favoriten (lokal wie `impala67FavModels` in state.js und SettingsAi.swift)

    static let favModelsKey = "impala67FavModels"

    static func modelKey(providerId: String, model: String) -> String {
        "\(providerId)::\(model)"
    }

    static func modelKey(_ model: AiModel) -> String {
        modelKey(providerId: model.providerId, model: model.id)
    }

    static func parseFavorites(_ raw: String) -> Set<String> {
        Set(raw.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty })
    }

    static func encodeFavorites(_ set: Set<String>) -> String {
        set.sorted().joined(separator: ",")
    }

    static func favoriteModels() -> Set<String> {
        parseFavorites(UserDefaults.standard.string(forKey: favModelsKey) ?? "")
    }

    var favoriteModels: Set<String> { Self.favoriteModels() }

    @discardableResult
    static func toggleFavorite(providerId: String, model: String) -> Set<String> {
        var set = favoriteModels()
        let key = modelKey(providerId: providerId, model: model)
        if !set.insert(key).inserted { set.remove(key) }
        UserDefaults.standard.set(encodeFavorites(set), forKey: favModelsKey)
        return set
    }

    @discardableResult
    static func toggleFavorite(_ model: AiModel) -> Set<String> {
        toggleFavorite(providerId: model.providerId, model: model.id)
    }

    // MARK: Schreiben

    static func patch(_ core: ImpalaCore, _ values: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: values) else { return }
        attempt("updateSettings", { try core.updateSettings(patchJson: String(decoding: data, as: UTF8.self)) })
    }

    static func select(_ core: ImpalaCore, providerId: String, model: String) {
        patch(core, ["aiProviderId": providerId, "aiModel": model])
    }

    /// Quellen ohne Schlüssel in die Einstellungen; Schlüssel nur in den Schlüsselbund. `clearedKey`: diese Quelle
    /// verliert ihren Schlüssel auch im Kern (`null` wie in PWA und Android) – ein mitsynchronisierter galt sonst weiter.
    static func saveSources(_ core: ImpalaCore, _ list: [AiSource], clearedKey: String? = nil) {
        patch(core, ["aiProviders": list.map { source in
            var entry: [String: Any] = ["id": source.id, "name": source.name, "base": source.base]
            if source.id == clearedKey { entry["key"] = NSNull() }
            return entry
        }])
    }

    /// Eine Quelle speichern (neu oder geändert); ein geänderter Schlüssel landet im Schlüsselbund.
    func save(_ core: ImpalaCore, _ source: AiSource) {
        let old = sources.first { $0.id == source.id }
        if old?.key != source.key { AiKeychain.set(source.key, for: source.id) }
        var list = sources
        if let i = list.firstIndex(where: { $0.id == source.id }) { list[i] = source } else { list.append(source) }
        let cleared = source.key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && old?.key.isEmpty == false
        Self.saveSources(core, list, clearedKey: cleared ? source.id : nil)
    }

    func remove(_ core: ImpalaCore, _ id: String) {
        AiKeychain.set("", for: id)
        Self.saveSources(core, sources.filter { $0.id != id })
        if providerId == id { Self.patch(core, ["aiProviderId": sources.first { $0.id != id }?.id ?? "", "aiModel": ""]) }
    }
}
