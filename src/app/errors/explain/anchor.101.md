# error[anchor.101]: InstructionFallbackNotFound

The program received instruction data whose first 8 bytes match none of its
instructions. Anchor routes each instruction by an 8-byte discriminator:
`sha256("global:<instruction_name>")[..8]`, with the name in snake_case.

## How it shows up

    Program log: AnchorError occurred. Error Code: InstructionFallbackNotFound. Error Number: 101. Error Message: Fallback functions are not supported.
    Program <program id> failed: custom program error: 0x65

## Common causes

From 6 Solana Stack Exchange questions with an answer:

1. **The instruction was built by hand without the discriminator** (4)
   Plain `TransactionInstruction`s and non-Anchor clients send only the arguments:

       // wrong: arguments only
       data: Buffer.from(args)
       // right: discriminator first, then the borsh-encoded arguments
       const disc = sha256.digest("global:initialize").slice(0, 8);
       data: Buffer.concat([Buffer.from(disc), Buffer.from(args)])

   With the Anchor client, `program.methods.initialize(..)` does this for you.

2. **A CPI encoded the data with `Instruction::new_with_borsh`** (1)
   That borsh-encodes your bytes again, adding a length prefix in front of the
   discriminator. Use `Instruction::new_with_bytes` with the discriminator and the
   arguments already concatenated, or the program's generated CPI module.

3. **The name the client hashes is not the name the program has** (1)
   A renamed instruction, one whose name collides with an Anchor or Solana item,
   or a trailing underscore: the hash changes with the name.

## How to tell which

If the program was redeployed or renamed something, regenerate the client from the
deployed IDL (`anchor build`, then use `target/idl` and `target/types`). If you
build instructions yourself, print the first 8 bytes you send and compare them with
the instruction's `discriminator` in the IDL.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/5870 · /q/6601 · /q/13985 · /q/19016 ·
/q/15958 · /q/9101
