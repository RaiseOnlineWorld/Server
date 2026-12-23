| Idx | Name | Direction | Fields | DataChannel.h | Notes |
|----:|------|-----------|--------|--------------:|-------|
|  0  | Hello                | c2s  | `uint8 bIsLittleEndian, uint32 LocalNetworkVersion, FString EncryptionToken, EEngineNetworkRuntimeFeatures NetFeatures` | :173 | `NetFeatures` is a uint16 bitflag |
|  1  | Welcome              | s2c  | `FString LevelName, FString GameName, FString RedirectURL` | :174 | Observed in pcap frame 1092 |
|  2  | Upgrade              | s2c  | `uint32 RemoteNetworkVersion, EEngineNetworkRuntimeFeatures NetFeatures` | :175 | `NetFeatures` uint16 |
|  3  | Challenge            | s2c  | `FString Challenge` | :176 | 8 uppercase hex chars in RiseOnline builds |
|  4  | Netspeed             | c2s  | `int32 Rate` | :177 | |
|  5  | Login                | c2s  | `FString ClientResponse, FString URL, FUniqueNetIdRepl UniqueId, FString OnlinePlatformName` | :178 | `FUniqueNetIdRepl` → `[u8 EncodingFlags]` + payload; IsEmpty flag (0x02) means no further bytes |
|  6  | Failure              | s2c  | `FString ErrorMsg` | :179 | Causes `UNetConnection::Close` on client |
|  9  | Join                 | c2s  | *(empty body)* | :180 | Just the leading uint8=9 |
| 10  | JoinSplit            | c2s  | `FString SplitURL, FUniqueNetIdRepl UniqueId` | :181 | Split-screen child player join |
| 12  | Skip                 | c2s  | `FGuid` (= 4× uint32 LE = 16 bytes) | :182 | Package skip request |
| 13  | Abort                | c2s  | `FGuid` | :183 | Abort of a not-yet-verified package |
| 15  | PCSwap               | **c2s** | `int32 ChildIndex` (INDEX_NONE=-1 for parent) | :184 | **See "PCSwap correction" below** |
| 16  | ActorChannelFailure  | c2s  | `int32 ChannelIndex` | :185 | Received + ignored by our server |
| 17  | DebugText            | bidi | `FString Text` | :186 | Debug/analytics only |
| 18  | NetGUIDAssign        | s2c  | `FNetworkGUID NetGUID, FString Path` | :187 | `FNetworkGUID`→`SerializeIntPacked64(ObjectId)`; UE5.8 widened from 32→64 bits (NetworkGuid.h:34) |
| 19  | SecurityViolation    | s2c  | `FString Reason` | :188 | Causes client kick + log |
| 20  | GameSpecific         | s2c  | `uint8 Type, FString Data` | :189 | Routed to `UGameInstance::HandleGameNetControlMessage` |
| 21  | EncryptionAck        | c2s  | *(empty body)* | :190 | |
| 22  | DestructionInfo      | s2c  | *(typed args empty; opaque `FActorDestructionInfo` stream follows)* | :191 | We expose a byte-passthrough `opaqueBytes` arg |
| 23  | CloseReason          | bidi | `FString Reason` | :192 | Attaches to `ENetCloseResult` chain |
| 24  | NetPing              | bidi | `ENetPingControlMessage PingType, FString PayloadStr` | :193 | `ENetPingControlMessage` uint8: 0 SetPingAddress (s2c), 1 SetAlternatePingAddress (s2c), 2 PingFailure (c2s) — `NetPing.h:89-96` |
