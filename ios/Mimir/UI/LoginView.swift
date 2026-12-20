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
            try await session.login(usernameOrEmail: username.trimmingCharacters(in: .whitespaces), password: password)
        } catch {
            self.error = error.localizedDescription
        }
    }
}

struct RegisterView: View {
    @EnvironmentObject private var session: Session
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
            Section("Hesap") {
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

    private func submit() async {
        isBusy = true
        error = nil
        defer { isBusy = false }
        do {
            let response = try await session.register(RegisterRequest(
                invitationToken: invitation.trimmingCharacters(in: .whitespacesAndNewlines),
                email: email.trimmingCharacters(in: .whitespaces),
                username: username.trimmingCharacters(in: .whitespaces),
                password: password
            ))
            result = response.message
        } catch {
            self.error = error.localizedDescription
        }
    }
}
