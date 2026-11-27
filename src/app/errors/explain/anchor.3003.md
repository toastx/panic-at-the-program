# error[anchor.3003]: AccountDidNotDeserialize

The account exists and has the right discriminator, but its bytes do not fit the
struct: it is shorter, or laid out differently, than the type expects.

## How it shows up

    Program log: AnchorError caused by account: vault. Error Code: AccountDidNotDeserialize. Error Number: 3003. Error Message: Failed to deserialize the account.
    Program <program id> failed: custom program error: 0xbbb

## Common causes

From 4 Solana Stack Exchange questions with an answer:

1. **The struct changed after accounts were written with the old layout** (3)
   Adding, removing or reordering fields in an upgrade breaks every existing
   account. Migrate them: add a new versioned type (`VaultV2`), realloc, and copy
   the fields over, or read the account as `AccountInfo` and branch on its length.
   On localnet, closing and re-creating the account is enough.

2. **`space` left out the 8-byte discriminator** (1)
   Anchor writes 8 bytes of discriminator before the data:

       #[account(init, payer = user, space = Vault::LEN)]      // wrong
       #[account(init, payer = user, space = 8 + Vault::LEN)]  // right

   `String` and `Vec` fields need their 4-byte length plus the largest content.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/1612 · /q/1953 · /q/7309 · /q/1993
