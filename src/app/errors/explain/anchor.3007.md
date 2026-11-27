# error[anchor.3007]: AccountOwnedByWrongProgram

An account's owner is not the program its type requires: an `Account<'info, T>`
must be owned by this program, a token account by the Token program.

## How it shows up

    Program log: AnchorError caused by account: vault. Error Code: AccountOwnedByWrongProgram. Error Number: 3007. Error Message: The given account is owned by a different program than expected.
    Program log: Left:
    Program log: <the owner it has>
    Program log: Right:
    Program log: <the owner it needs>
    Program <program id> failed: custom program error: 0xbbf

## Common causes

From 5 Solana Stack Exchange questions with an answer:

1. **The account was never initialized** (2)
   `Left` is `11111111111111111111111111111111`: the address holds SOL but no data,
   a wallet, or a PDA that was funded but never created by its program. Run its
   init instruction. (An address with nothing at all, not even SOL, fails with
   `AccountNotInitialized`, 3012, in Anchor 0.32.)

2. **A wallet address was passed where a token account belongs** (1)
   For `Account<'info, TokenAccount>`, pass the token account (usually the ATA from
   `getAssociatedTokenAddressSync(mint, wallet)`), not the wallet.

3. **The accounts do not match the `#[derive(Accounts)]` struct** (1)
   Different names, or a different order in a hand-built instruction, put an
   account in another account's slot. Use `accountsStrict` to see the full list.

4. **The program id differs between clusters** (1)
   A dependency built for devnet points at a devnet program on mainnet. Check
   feature flags such as `features = ["devnet"]`.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/7502 · /q/8039 · /q/4098 · /q/8029 · /q/5506
