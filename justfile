set quiet := true
default_wallet := 'test'
default_private := 'false'

# list of recipes
default:
  echo default_wallet = {{default_wallet}}
  echo default_private = {{default_private}}
  echo
  just --list

# format the project code
[group('dev')]
fmt:
    cargo +nightly fmt

# build the project
[group('dev')]
build: fmt
    cargo build


# test the project
[group('dev')]
test:
    cargo test

# start regtest bitcoind in /tmp/bitcoind directory
[group('regtest')]
start:
    mkdir -p /tmp/bitcoind; bitcoind -datadir=/tmp/bitcoind -regtest -server -fallbackfee=0.0002 -rpcallowip=0.0.0.0/0 -rpcbind=0.0.0.0 -blockfilterindex=1 -peerblockfilters=1 -daemon

# stop regtest bitcoind
[group('regtest')]
stop:
    pkill bitcoind

# stop and delete regtest bitcoind data
[group('regtest')]
reset: stop
    rm -rf /tmp/bitcoind

# create a regtest wallet
[group('regtest')]
create wallet=default_wallet:
    bitcoin-cli -datadir=/tmp/bitcoind -regtest createwallet {{wallet}}

# load regtest wallet
[group('regtest')]
load wallet=default_wallet:
    bitcoin-cli -datadir=/tmp/bitcoind -regtest loadwallet {{wallet}}

# unload regtest wallet
[group('regtest')]
unload wallet=default_wallet:
    bitcoin-cli -datadir=/tmp/bitcoind -regtest unloadwallet {{wallet}}

# view debug log for regtest wallet address
[group('regtest')]
debug:
    less +G /tmp/bitcoind/regtest/debug.log

# get regtest wallet address
[group('regtest')]
address wallet=default_wallet:
    bitcoin-cli -datadir=/tmp/bitcoind -regtest -rpcwallet={{wallet}} getnewaddress

# generate n new blocks to given address
[group('regtest')]
generate n address:
    bitcoin-cli -datadir=/tmp/bitcoind -regtest generatetoaddress {{n}} {{address}}

# get regtest wallet balance
[group('regtest')]
balance wallet=default_wallet:
    bitcoin-cli -datadir=/tmp/bitcoind -regtest -rpcwallet={{wallet}} getbalance

# list wallet descriptors info, private = (true | false)
[group('regtest')]
descriptors private wallet=default_wallet:
    bitcoin-cli -datadir=/tmp/bitcoind -regtest -rpcwallet={{wallet}} listdescriptors {{private}}

# send n btc to address from wallet
[group('regtest')]
send n address wallet=default_wallet:
    bitcoin-cli -named -datadir=/tmp/bitcoind -regtest -rpcwallet={{wallet}} sendtoaddress address={{address}} amount={{n}}

# manually created bitcoin-cli RPC command, see just rpc help
[group('regtest')]
rpc command wallet=default_wallet:
    bitcoin-cli -named -datadir=/tmp/bitcoind -regtest -rpcwallet={{wallet}} {{command}}

# remove test sqlite and redb data files
[group('test')]
remove:
    rm test_data/*.sqlite test_data/*.redb

# run with test data
[group('test')]
run *args:
    cargo run -- -c ./test_data/btcsync.toml -d ./test_data {{args}}

