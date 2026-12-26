import SwiftUI

struct LoginView: View {
    @EnvironmentObject private var session: Session
    @State private var username = ""
    @State private var password = ""
    @State private var error: String?
    @State private var isBusy = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Kullanıcı adı ya da e-posta", text: $username)
                        .textContentType(.username)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    SecureField("Parola", text: $password)
                        .textContentType(.password)
                }
                Section {
                    Button {
                        Task { await submit() }
                    } label: {
                        if isBusy { ProgressView() } else { Text("Giriş yap") }
                    }
                    .disabled(isBusy || username.isEmpty || password.isEmpty)
                    ErrorText(message: error)
                }
                Section {
                    NavigationLink("Davetim var, kayıt ol") { RegisterView() }
                }
            }
            .navigationTitle("Mimir")
        }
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
        Form {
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
