# error[runtime.NotEnoughAccountKeys]: insufficient account keys for instruction

The instruction was passed fewer accounts than the program reads.

## How it shows up

    Program <program id> failed: insufficient account keys for instruction

The client reports `Error processing Instruction 0: insufficient account keys for instruction`.

## Common causes

From 6 Solana Stack Exchange questions with an answer:

1. **The instruction's `keys` are empty or short** (2)
   Every account the program reads has to be listed, in the order it reads them:

       new TransactionInstruction({
         programId,
         keys: [
           { pubkey: payer.publicKey, isSigner: true, isWritable: true },
           { pubkey: pda, isSigner: false, isWritable: true },
           { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
         ],
         data,
       });

2. **The CLI or validator is older than the instruction** (2)
   The Associated Token program changed how many accounts it takes. An old local
   validator runs the old program; update the Solana tools.

3. **An account the program expects to own is a plain system account** (1)
   Create the account and assign it to the program before the call.

4. **A program reports a rejected input as this error** (1)
   Metaplex Token Metadata does so for a creator marked `verified: true` who does
   not sign the transaction. Mark only the signing creator as verified.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/5066 · /q/7244 · /q/2912 · /q/3094 · /q/9641 · /q/4113
