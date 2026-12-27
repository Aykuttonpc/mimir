import SwiftUI

struct LoginView: View {
    @EnvironmentObject private var session: Session
    @State private var username = ""
    @State private var password = ""
    @State private var error: String?
    @State private var isBusy = false

    var body: some View {
        NavigationStack {
            WellPage {
                Text("Mimir").font(.mimirBrand).foregroundStyle(Theme.text).accessibilityAddTraits(.isHeader)
                VStack(spacing: 12) {
                    TextField("Kullanıcı adı ya da e-posta", text: $username)
                        .textContentType(.username)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .mimirField()
                    SecureField("Parola", text: $password)
                        .textContentType(.password)
                        .mimirField()
                }
                ErrorText(message: error)
                Button {
                    Task { await submit() }
                } label: {
                    if isBusy { ProgressView() } else { Text("Giriş yap") }
                }
                .buttonStyle(PrimaryButton())
                .disabled(isBusy || username.isEmpty || password.isEmpty)
                VStack(spacing: 0) {
                    NavigationLink { ResetView(account: username) } label: { link("Şifremi unuttum") }
                    NavigationLink { RegisterView() } label: { link("Davetim var, kayıt ol") }
                }
            }
            .navigationTitle("Mimir")
            .toolbar(.hidden, for: .navigationBar)
        }
    }

    private func link(_ text: String) -> some View {
        Text(text).font(.subheadline).underline().frame(minHeight: 44).contentShape(Rectangle())
    }

    private func submit() async {
        isBusy = true
        defer { isBusy = false }
        do {
            try await session.login(username: username.trimmingCharacters(in: .whitespaces), password: password)
        } catch {
            self.error = error.localizedDescription
        }
    }
}

struct RegisterView: View {
    @State private var invitation = ""
    @State private var email = ""
    @State private var username = ""
    @State private var password = ""
    @State private var error: String?
    @State private var result: String?
    @State private var isBusy = false

    var body: some View {
        MimirList {
            Section("Davet") {
                TextField("Davet kodu", text: $invitation)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            }
            Section {
                TextField("E-posta", text: $email)
                    .textContentType(.emailAddress)
                    .keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                TextField("Kullanıcı adı", text: $username)
                    .textContentType(.username)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                SecureField("Parola", text: $password)
                    .textContentType(.newPassword)
            } header: {
                Text("Hesap")
            } footer: {
                Text("Kullanıcı adı en az 3 karakter: Türkçe karakter ve boşluk olmadan harf, rakam, alt çizgi. Parola en az 8 karakter.")
            }
            Section {
                Button {
                    Task { await submit() }
                } label: {
                    if isBusy { ProgressView() } else { Text("Kayıt ol") }
                }
                .buttonStyle(PrimaryButton())
                .listRowInsets(EdgeInsets())
                .disabled(isBusy || invitation.isEmpty || email.isEmpty || username.isEmpty || password.isEmpty)
                ErrorText(message: error)
                if let result {
                    Text(result).font(.footnote)
                }
            }
        }
        .navigationTitle("Kayıt")
    }

    // Sunucudaki kuralların aynısı; sunucu hangi alanı reddettiğini söylemez.
    private var problem: String? {
        if !email.contains("@") { return "Geçerli bir e-posta adresi yaz." }
        if name.range(of: "^[a-zA-Z0-9_]{3,50}$", options: .regularExpression) == nil {
            return "Kullanıcı adında yalnızca harf, rakam ve alt çizgi olabilir; Türkçe karakter ve boşluk olmaz. 3-50 karakter."
        }
        // Sunucu uzunluğu UTF-16 birimiyle sayar.
        if !(8...72).contains(password.utf16.count) { return "Parola 8-72 karakter olmalı." }
        return nil
    }

    private var name: String { username.trimmingCharacters(in: .whitespaces) }

    private func submit() async {
        error = problem
        if error != nil { return }
        isBusy = true
        defer { isBusy = false }
        do {
            let response = try await APIClient.register(RegisterRequest(
                invitationToken: invitation.trimmingCharacters(in: .whitespacesAndNewlines),
                email: email.trimmingCharacters(in: .whitespaces),
                username: name,
                password: password
            ))
            result = response.message
        } catch {
            self.error = error.localizedDescription
        }
    }
}

/// Kod isteme ve yeni parola; doğrulama e-postası ulaşmayan kayıtlar da buradan ilerler.
struct ResetView: View {
    @EnvironmentObject private var session: Session
    @State var account: String
    @State private var sent = false
    @State private var code = ""
    @State private var password = ""
    @State private var again = ""
    @State private var error: String?
    @State private var result: String?
    @State private var isBusy = false

    var body: some View {
        MimirList {
            Section {
                TextField("Kullanıcı adı ya da e-posta", text: $account)
                    .textContentType(.username)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .disabled(sent)
            } footer: {
                Text(sent
                    ? "Bu hesap varsa e-postasına 8 haneli bir kod gitti. Gelmediyse istenmeyen posta klasörüne de bak."
                    : "E-postana 15 dakika geçerli bir kod göndeririz. Doğrulama e-postası ulaşmadıysa da bu yolu kullan.")
            }
            if sent && result == nil {
                Section {
                    TextField("E-postadaki kod", text: $code)
                        .textContentType(.oneTimeCode)
                        .keyboardType(.numberPad)
                    SecureField("Yeni parola", text: $password).textContentType(.newPassword)
                    SecureField("Yeni parola, tekrar", text: $again).textContentType(.newPassword)
                } footer: {
                    Text("Parola en az 8 karakter.")
                }
            }
            Section {
                if let result {
                    Text(result)
                } else {
                    Button {
                        Task { await (sent ? reset() : request()) }
                    } label: {
                        if isBusy { ProgressView() } else { Text(sent ? "Parolayı yenile" : "Kod gönder") }
                    }
                    .buttonStyle(PrimaryButton())
                    .listRowInsets(EdgeInsets())
                    .disabled(isBusy || account.isEmpty || (sent && (code.isEmpty || password.isEmpty)))
                    if sent {
                        Button("Kod gelmedi, yeniden gönder") { Task { await request() } }.disabled(isBusy)
                    }
                }
                ErrorText(message: error)
            }
        }
        .navigationTitle("Şifre yenile")
    }

    private func request() async {
        await run {
            try await session.core.run("forgotPassword", ["account": account])
            code = ""
            sent = true
        }
    }

    private func reset() async {
        // Sunucu uzunluğu UTF-16 birimiyle sayar.
        guard (8...72).contains(password.utf16.count) else { error = "Parola 8-72 karakter olmalı."; return }
        guard password == again else { error = "Parolalar aynı değil."; return }
        await run {
            let status: String = try await session.core.call("resetPassword", ["account": account, "code": code, "password": password])
            result = status == "Active"
                ? "Parolan yenilendi. Geri dönüp yeni parolanla gir."
                : "Parolan yenilendi, e-postan doğrulandı. Yönetici onaylayınca giriş yapabilirsin."
        }
    }

    private func run(_ work: () async throws -> Void) async {
        isBusy = true
        error = nil
        defer { isBusy = false }
        do { try await work() } catch { self.error = error.localizedDescription }
    }
}
