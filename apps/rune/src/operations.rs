const REQUEST_EMAIL: &str = "mutation($email:String!,$native:Boolean!){requestEmailSignIn(email:$email,native:$native)}";
const VERIFY_CODE: &str = "mutation($requestId:ID!,$code:String!){verifySignInCode(requestId:$requestId,code:$code){token refreshToken user{id name email}}}";
const DEMO: &str = "mutation($email:String!,$password:String!){demoSignIn(email:$email,password:$password){token refreshToken user{id name email}}}";
const SEND_LINK: &str = "mutation($email:String!) {requestMagicLink(email:$email)}";
const SEND_DELETION_CODE: &str = "mutation($email:String!){requestAccountDeletion(email:$email)}";
const DELETE_ACCOUNT: &str = "mutation($email:String!,$code:String!){deleteAccount(email:$email,code:$code,confirmed:true)}";
const VERIFY: &str = "mutation($token:String!) {verifyMagicLink(token:$token){token refreshToken user{id name email}}}";
const REFRESH: &str = "mutation($refresh:String!) {refreshToken(refreshToken:$refresh){token refreshToken user{id name email}}}";
const REGISTER: &str = "mutation {passkeyRegisterStart{optionsJSON}}";
const ENROLL: &str = "mutation($response:String!,$nickname:String){passkeyRegisterFinish(response:$response,nickname:$nickname){id}}";
const PASSKEY: &str = "mutation($email:String){passkeyAuthStart(email:$email){optionsJSON}}";
const AUTHENTICATE: &str = "mutation($response:String!){passkeyAuthFinish(response:$response){token refreshToken user{id name email}}}";
const PASSKEYS: &str = "query {myPasskeys{id nickname createdAt lastUsedAt backedUp}}";
const REVOKE: &str = "mutation($id:String!){passkeyRevoke(id:$id)}";
const DEVICE: &str = "mutation($code:String){requestDeviceCode(code:$code){code expiresAt}}";
const POLL: &str = "mutation($code:String!){pollDeviceCode(code:$code){status webUrl token refreshToken user{id name email}}}";
const APPROVE: &str = "mutation($code:String!){approveDeviceCode(code:$code)}";
const REDIRECT: &str = "mutation($code:String!,$web:String!){redirectDeviceCode(code:$code,webUrl:$web)}";
#[cfg(not(target_arch = "wasm32"))]
const CONFIRM: &str = "mutation($code:String!){confirmDeviceCodeRedirect(code:$code)}";
const REDIRECT_STATE: &str = "query($code:String!){deviceCodeRedirect(code:$code){confirmed webUrl}}";

const PROFILE: &str = "query {
    me {id email name}
    myHousehold {id inviteCode}
    canManageBabies
    archivedBabies {id name birthDate birthWeightG gender}
    myBabies {id name birthDate birthWeightG gender}
    householdMembers {id name email}
}";
const JOIN: &str = "mutation($code:String!){joinHousehold(inviteCode:$code){id}}";
const INVITE: &str = "mutation($email:String!){invitePartner(email:$email)}";
const ADD_BABY: &str = "mutation($name:String!,$birthDate:String!,$birthWeightG:Int,$gender:Gender){
    addBaby(name:$name,birthDate:$birthDate,birthWeightG:$birthWeightG,gender:$gender){id name birthDate birthWeightG gender}
}";
const EDIT_BABY: &str = "mutation($id:String!,$name:String!,$birthDate:String!,$birthWeightG:Int,$gender:Gender){
    updateBaby(id:$id,name:$name,birthDate:$birthDate,birthWeightG:$birthWeightG,gender:$gender){id name birthDate birthWeightG gender}
}";

const RECENT: &str = "query($babyId:String!,$limit:Int!){
    recentEvents(babyId:$babyId,limit:$limit,includeRunning:true){id version babyId loggedById createdAt type startedAt endedAt metadata}
}";
const CHANGES: &str = "query HouseholdChanges($after:String){householdChanges(after:$after)}";
const SHARED_RECENT: &str = "query($babyId:String!,$limit:Int!){
    recentEvents(babyId:$babyId,limit:$limit,includeRunning:true,includePaused:true){id version babyId loggedById createdAt type startedAt endedAt metadata paused}
}";
#[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
const VOICE_LATEST: &str = "query($baby:String!,$type:String!,$limit:Int!){
    me{id} myHousehold{id} myBabies{id}
    matches:recentEvents(babyId:$baby,type:$type,limit:$limit){id version babyId createdAt type startedAt endedAt metadata}
}";
#[cfg(any(test, all(target_os = "android", feature = "android-voice")))]
const VOICE_PERIOD: &str = "query($baby:String!,$start:String!,$end:String!){
    me{id} myHousehold{id} myBabies{id}
    matches:eventsOverlappingRange(babyId:$baby,rangeStart:$start,rangeEnd:$end){id version babyId createdAt type startedAt endedAt metadata}
}";
const RANGE: &str = "query($babyId:String!,$start:String!,$end:String!){
    eventsOverlappingRange(babyId:$babyId,rangeStart:$start,rangeEnd:$end){id version babyId loggedById createdAt type startedAt endedAt metadata}
}";
const SHARED_RANGE: &str = "query($babyId:String!,$start:String!,$end:String!){
    eventsOverlappingRange(babyId:$babyId,rangeStart:$start,rangeEnd:$end){id version babyId loggedById createdAt type startedAt endedAt metadata paused}
}";
macro_rules! create_event {
    ($args:literal, $extra:literal) => {
        concat!("mutation($operationId:ID,$id:String!,$babyId:String!,$queuedMs:Float,$type:EventType!,$startedAt:String,$endedAt:String,
    $feedMeta:FeedMetadataInput,$pumpMeta:PumpMetadataInput,$sleepMeta:SleepMetadataInput,$diaperMeta:DiaperMetadataInput,$noteMeta:NoteMetadataInput){
    logEvent(operationId:$operationId,id:$id,babyId:$babyId,queuedMs:$queuedMs,type:$type,startedAt:$startedAt,endedAt:$endedAt,
        feedMeta:$feedMeta,pumpMeta:$pumpMeta,sleepMeta:$sleepMeta,diaperMeta:$diaperMeta,noteMeta:$noteMeta", $args, "){
        id version babyId loggedById createdAt type startedAt endedAt metadata ", $extra, "
    }
}")
    };
}
const CREATE: &str = create_event!("", "");
const SHARED_CREATE: &str = create_event!(",sharedPauses:true", "paused superseded");
const EDIT: &str = "mutation($operationId:ID,$expectedVersion:Int,$predecessorId:ID,$id:String!,$startedAt:String,$endedAt:String,
    $feedMeta:FeedMetadataInput,$pumpMeta:PumpMetadataInput,$sleepMeta:SleepMetadataInput,$diaperMeta:DiaperMetadataInput,$noteMeta:NoteMetadataInput){
    updateEvent(operationId:$operationId,expectedVersion:$expectedVersion,predecessorId:$predecessorId,id:$id,startedAt:$startedAt,endedAt:$endedAt,
        feedMeta:$feedMeta,pumpMeta:$pumpMeta,sleepMeta:$sleepMeta,diaperMeta:$diaperMeta,noteMeta:$noteMeta){
        id version babyId loggedById createdAt type startedAt endedAt metadata
    }
}";
const SHARED_EDIT: &str = "mutation($operationId:ID,$expectedVersion:Int,$predecessorId:ID,$id:String!,$startedAt:String,$endedAt:String,$paused:Boolean,
    $feedMeta:FeedMetadataInput,$pumpMeta:PumpMetadataInput,$sleepMeta:SleepMetadataInput,$diaperMeta:DiaperMetadataInput,$noteMeta:NoteMetadataInput){
    updateEvent(operationId:$operationId,expectedVersion:$expectedVersion,predecessorId:$predecessorId,id:$id,startedAt:$startedAt,endedAt:$endedAt,paused:$paused,
        feedMeta:$feedMeta,pumpMeta:$pumpMeta,sleepMeta:$sleepMeta,diaperMeta:$diaperMeta,noteMeta:$noteMeta){
        id version babyId loggedById createdAt type startedAt endedAt metadata paused superseded
    }
}";
const DELETE: &str = "mutation($operationId:ID,$expectedVersion:Int,$predecessorId:ID,$id:String!){deleteEvent(operationId:$operationId,expectedVersion:$expectedVersion,predecessorId:$predecessorId,id:$id)}";

const GROWTH: &str = "query($babyId:String!){
    measurements(babyId:$babyId,limit:200){id babyId measuredAt weightG lengthMm headMm notes}
}";
const MEASURE: &str = "mutation($babyId:String!,$measuredAt:String!,$weightG:Int,$lengthMm:Int,$headMm:Int,$notes:String){
    addMeasurement(babyId:$babyId,measuredAt:$measuredAt,weightG:$weightG,lengthMm:$lengthMm,headMm:$headMm,notes:$notes){
        id babyId measuredAt weightG lengthMm headMm notes
    }
}";
const EDIT_MEASUREMENT: &str = "mutation($id:String!,$measuredAt:String!,$weightG:Int,$lengthMm:Int,$headMm:Int,$notes:String){
    updateMeasurement(id:$id,measuredAt:$measuredAt,weightG:$weightG,lengthMm:$lengthMm,headMm:$headMm,notes:$notes){
        id babyId measuredAt weightG lengthMm headMm notes
    }
}";
const DELETE_MEASUREMENT: &str = "mutation($id:String!){deleteMeasurement(id:$id)}";
