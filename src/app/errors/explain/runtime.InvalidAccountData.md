# error[runtime.InvalidAccountData]: invalid account data for instruction

An account's data is not what the program expects: missing, not initialized, the
wrong type, or the wrong size.

## How it shows up

    Program log: Error: InvalidAccountData
    Program <program id> failed: invalid account data for instruction

The client reports `Error processing Instruction 0: invalid account data for instruction`.

## Common causes

From 8 Solana Stack Exchange questions with an answer:

1. **The account was not created, or not confirmed, before it was used** (4)
   Deriving a PDA with `findProgramAddressSync` does not create it. And a
   transaction that creates an account has to be confirmed before the next one
   simulates against it:

       await connection.confirmTransaction(createSig, "confirmed");
       const connection = new Connection(url, "confirmed");

2. **Tokens were sent to a wallet instead of its token account** (2)
   Token transfers go to a token account. Derive the recipient's ATA, and create it
   in the same transaction if it does not exist:

       const ata = getAssociatedTokenAddressSync(mint, recipient);
       tx.add(createAssociatedTokenAccountIdempotentInstruction(payer, ata, recipient, mint));

3. **"Owner" means two things in SPL Token** (1)
   The authority that signs transfers is not the program that owns the account.
   Pass the wallet or multisig as `owner`, never `TOKEN_PROGRAM_ID`.

4. **A Token-2022 mint with extensions has the wrong size** (1)
   Token-2022 needs the mint to be exactly its size, no more:
   `space = getMintLen([ExtensionType.ConfidentialTransferMint])`.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/6646 · /q/14575 · /q/14544 · /q/18783 ·
/q/3386 · /q/5080 · /q/6789 · /q/22539
