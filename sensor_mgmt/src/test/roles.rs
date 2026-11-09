#[cfg(test)]
pub mod tests {
    use uuid::{uuid, Uuid};

    pub const TEST_SYS_ROLE: Uuid = uuid!("1e804d35-c8e3-49ee-86d4-3e556a82a1af");
    pub const TEST_SYS_ROLE2: Uuid = uuid!("3e804d35-c8e3-49ee-86d4-3e556a82a1af");

    pub const TEST_ROLE: Uuid = uuid!("2e804d35-c8e3-49ee-86d4-3e556a82a1af");
    pub const TEST_ROLE2: Uuid = uuid!("4e804d35-c8e3-49ee-86d4-3e556a82a1af");

    pub const TEST_ROLE_THAT_NOT_EXISTS_BUT_IS_VALID: Uuid =
        uuid!("5e804d35-c8e3-49ee-86d4-3e556a82a1af");
}
