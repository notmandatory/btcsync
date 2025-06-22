# BDK Sync Tool

## Testing

### Prerequisites

1. `bitcoind`
2. `bitcoin-cli`
3. `nostr-rs-relay`
4. `jq`
5. `just`

### Setup regtest bitcoind with `just` commands

1. Start bitcoind in regtest mode and create a test wallet
    ```shell
    just start
    just create
    ```
2. Generate blocks to a new test wallet address
    ```shell
    just generate 110 $(just address)
    ```
3. Get the test wallet balance and look at the debug log
     ```shell
     just balance
     just debug
     ```
   
### Create test wallets and descriptors to add to btcsync configuration 

1. Create test wallets in bitcoind
    ```shell
   just create wallet1
   just create wallet2
   ```
2. Get wpkh descriptors from bitcoind
    ```shell
   just descriptors false wallet1 | jq '[.descriptors[].desc]' | grep \"wpkh
   just descriptors false wallet2 | jq '[.descriptors[].desc]' | grep \"wpkh
   ```
3. Add descriptors to test_data/btcsync.toml file; manually converted to multipath descriptors, eg.
   ```toml
   [wallets.wallet1]
   descriptor = "wpkh([034f5f51/84h/1h/0h]tpubDDWjzG5REUqcdLU4R5XT8ngr3FRGAH1AsHxz9zvgzz7FyFFhrJGTMcWYW8FJBLKMUrwoEf8Si1pQN4NrzWcmj7Qorxt91vfKj4Acdewy8Tp/<0;1>/*)"

   [wallets.wallet2]
   descriptor = "wpkh([d1b74dd8/84h/1h/0h]tpubDCuLMtvCfnKwv5HtEKmc7fNnxTBejzUkozYspxXjFK3gBGiQ1ZYn2CY252Dh49hFrekJVkdGrV3ERPLMMEkzFJEMWFeyn4hKKnME29Be4tf/<0;1>/*)"
   ```
   
### Send to and from test wallets

1. Send from default wallet to test wallets
    ```shell
   just send 10 $(just address wallet1)
   just send 20 $(just address wallet2)
   ```
2. Confirm new transactions with a new block
   ```shell
   just generate 1 $(just address)
   ```
3. Send from test wallet1 back to default wallet
   ```shell
   just send 1 $(just address) wallet1
   just send 2 $(just address) wallet2
   ```
4. Confirm new transactions with a new block
   ```shell
   just generate 1 $(just address)
   ```

## License

This software is dual-licensed under the MIT License and the Apache License 2.0. You may choose to use it under either license.
