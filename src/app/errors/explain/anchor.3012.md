# error[anchor.3012]: AccountNotInitialized

The program expected an account that already holds its data, and found nothing
at that address.

## How it shows up

    Program log: AnchorError caused by account: vault. Error Code: AccountNotInitialized. Error Number: 3012. Error Message: The program expected this account to be already initialized.
    Program <program id> failed: custom program error: 0xbc4

Anchor raises it when the address is owned by the System Program and holds 0
lamports: there is no account there at all.

## Common causes

From 3 Solana Stack Exchange questions with an answer:

1. **Nothing has created the account yet** (2)
   Run the instruction that initializes it first. If someone else's program owns
   it (a protocol's config or permission PDA), it has to be created by them.

2. **`anchor test` deployed the program as non-upgradeable** (1)
   The test validator loads programs with the non-upgradeable loader, so there is
   no `program_data` account to read. Set this in `Anchor.toml` if the program
   reads its own program data:

       [test]
       upgradeable = true

## Also check

The transaction that creates the account was confirmed before this one ran. A
`sendTransaction` without waiting, or a connection at a lower commitment than the
next simulation, reads the account before it exists. The answers for
`runtime.InvalidAccountData` show this more often than any other cause.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/23596 · /q/6502 · /q/4632
