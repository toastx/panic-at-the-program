# error[runtime.BlockhashNotFound]: Blockhash not found

The node that received the transaction does not know its blockhash: it expired
before the transaction landed, or the node never saw it.

## How it shows up

    Transaction simulation failed: Blockhash not found

A transaction-level error, found before anything runs. The same expiry, caught
after sending instead, is web3.js's `TransactionExpiredBlockheightExceededError`:
`Signature … has expired: block height exceeded`.

## Common causes

From 6 Solana Stack Exchange questions with an answer:

1. **The blockhash expired before the transaction landed** (2)
   A blockhash lives about 150 blocks (~1 minute). A user slow to sign, or a
   transaction that never gets in because of congestion, outlives it. Fetch the
   blockhash right before signing, at `confirmed`, and add a priority fee when the
   network is busy:

       const { blockhash, lastValidBlockHeight } = await connection.getLatestBlockhash("confirmed");
       tx.add(ComputeBudgetProgram.setComputeUnitPrice({ microLamports: 10_000 }));

2. **The blockhash came from a node ahead of the one that received it** (2)
   Or from a minority fork. Retry with a fresh blockhash.

3. **The wallet is on a different cluster than your RPC** (1)
   A devnet blockhash sent to mainnet is unknown there. Switch the wallet's network.

4. **The commitments disagree** (1)
   Use the same commitment for `getLatestBlockhash` and `preflightCommitment`.

## Seen on Stack Exchange

https://solana.stackexchange.com/q/6093 · /q/9482 · /q/295 · /q/12113 · /q/4784 · /q/15682
