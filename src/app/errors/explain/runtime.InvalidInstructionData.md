# error[runtime.InvalidInstructionData]: invalid instruction data

The program could not decode the instruction's data.

## How it shows up

    Program <program id> failed: invalid instruction data

The client reports `Error processing Instruction 0: invalid instruction data`.

## Common causes

From 5 Solana Stack Exchange questions with an answer:

1. **A native program's instruction was encoded with borsh** (2)
   The System, Stake and BPF Loader programs use bincode: the instruction index is
   a 4-byte little-endian `u32`, not one byte. Stake's `Deactivate` is:

       data: Buffer.from([5, 0, 0, 0])   // not Buffer.from([5])

   Prefer the library's builders (`StakeProgram.deactivate(..)`).

2. **The validator is older than the client's instruction** (2)
   A local validator that predates `SetComputeUnitLimit` rejects it. Update
   `solana-test-validator`, or match the client to the validator.

3. **An address lookup table was created with a slot that is not recent** (1)
   `createLookupTable` needs a recent slot on the main fork:
   `recentSlot: await connection.getSlot("finalized")`.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/9589 · /q/18643 · /q/127 · /q/5600 · /q/4031
