#[cfg(test)]
pub mod tests {
    use uuid::{uuid, Uuid};

    #[derive(Debug, Clone)]
    pub struct TestUser {
        pub id: Uuid,
        pub name: &'static str,
        pub email: &'static str,
        pub verified: bool,
    }

    // --- Test Users

    pub const JOHN: TestUser = TestUser {
        id: uuid!("587EED02-3829-4660-B7FD-B02743C3941A"),
        email: "john@gmail.com",
        name: "John Doe",
        verified: true,
    };
    pub const ANNE: TestUser = TestUser {
        id: uuid!("1DB2CE41-9748-4AB7-9A4B-68CF14D0DD0F"),
        email: "anne@gmail.com",
        name: "Anne Clark",
        verified: true,
    };
    pub const JACK: TestUser = TestUser {
        id: uuid!("58d52d19-e08a-4aa7-85d8-f955b18431fe"),
        email: "jack@gmail.com",
        name: "Jack Frags",
        verified: true,
    };
    /// NOTE Jane is a not verified user account
    pub const JANE: TestUser = TestUser {
        id: uuid!("765EED02-3829-4660-B7FD-B02743C3941A"),
        email: "jane@gmail.com",
        name: "Jane Dane",
        verified: false,
    };
}
