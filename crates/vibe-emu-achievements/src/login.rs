use zeroize::Zeroizing;

/// Move credentials directly from the sign-in form to the player thread.
/// Deliberately neither serializable nor printable.
#[derive(Default)]
pub struct Credentials {
    username: String,
    password: Zeroizing<String>,
}

impl Credentials {
    /// In-memory editor buffers. Dropping the form clears its password.
    pub fn fields(&mut self) -> (&mut String, &mut String) {
        (&mut self.username, &mut self.password)
    }

    pub fn complete(&self) -> bool {
        !self.username.trim().is_empty() && !self.password.is_empty()
    }

    pub fn new(username: String, password: String) -> Self {
        Self {
            username,
            password: Zeroizing::new(password),
        }
    }
}

fn valid(field: &str) -> bool {
    !field.is_empty() && field.len() <= 1024 && !field.contains('\0')
}

/// An opaque credential returned by RetroAchievements. Only the account
/// owner and its OS credential store need these bytes. Never include them
/// in a progress snapshot, configuration, log or emulated state.
#[derive(Clone, PartialEq, Eq)]
pub struct LoginToken(Zeroizing<Vec<u8>>);

impl LoginToken {
    pub(crate) fn new(user: &str, token: &str) -> Option<Self> {
        if !valid(user.trim()) || !valid(token) {
            return None;
        }
        let mut bytes = Zeroizing::new(Vec::with_capacity(user.len() + 1 + token.len()));
        bytes.extend_from_slice(user.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(token.as_bytes());
        Some(Self(bytes))
    }

    /// Restore a record previously written by `as_bytes`. The service
    /// validates the token before it receives a game hash.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        let bytes = Zeroizing::new(bytes);
        let (user, token) = std::str::from_utf8(&bytes).ok()?.split_once('\0')?;
        (valid(user.trim()) && valid(token)).then_some(Self(bytes))
    }

    /// For protected storage only. Contains both the username and token.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn parts(&self) -> (&str, &str) {
        // Both constructors validate UTF-8 and the single separator.
        std::str::from_utf8(&self.0)
            .unwrap()
            .split_once('\0')
            .unwrap()
    }

    /// Canonical username for the signed-in account.
    pub fn username(&self) -> &str {
        self.parts().0
    }
}

/// A password for the initial request or the result of a previous login.
pub enum Login {
    Password(Credentials),
    Token(LoginToken),
}

impl From<Credentials> for Login {
    fn from(value: Credentials) -> Self {
        Self::Password(value)
    }
}

impl From<LoginToken> for Login {
    fn from(value: LoginToken) -> Self {
        Self::Token(value)
    }
}

impl Login {
    pub(crate) fn fields(&self) -> Option<(&str, &str)> {
        match self {
            Self::Password(form) => {
                let name = form.username.trim();
                (valid(name) && valid(&form.password)).then_some((name, &form.password))
            }
            Self::Token(record) => Some(record.parts()),
        }
    }
}
