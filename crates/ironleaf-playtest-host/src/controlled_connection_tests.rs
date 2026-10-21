//! Private lower-driver fixtures. No service UUID, native registry qualification,
//! confirmed directory durability or real-client acceptance is manufactured.
use super::*;
use ironleaf_host::session_authority::{SessionAuthority, AuthorityError};
use std::{fs, sync::atomic::{AtomicU64, Ordering}, time::Duration};
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
fn show(error: impl fmt::Debug)->String { format!("{error:?}") }
fn store()->Result<HostStore,String> {
    let base=std::env::temp_dir();
    for _ in 0..32 {
        let path=base.join(format!("ironleaf-controlled-{}-{}",std::process::id(),NEXT_ROOT.fetch_add(1,Ordering::Relaxed)));
        match fs::create_dir(&path) {
            Ok(())=>return HostStore::open(&path,ironleaf_storage::RecordLimits {
                maximum_bytes:1_048_576,maximum_entries:4096 }).map_err(show),
            Err(error) if error.kind()==std::io::ErrorKind::AlreadyExists=>{},
            Err(error)=>return Err(show(error)),
        }
    }
    Err("bounded fixture root allocation exhausted".into())
}
#[test]
fn resident_borrow_rejects_wrong_identity_and_freeze_without_extracting_owner()->Result<(),String> {
    let (owner,policy)=saved_stamp_tests::fixture()?;
    let profile=owner.policy();
    let mut resident=ResidentSurvivalSession::adopt_initial(store()?,owner,policy,Instant::now()+Duration::from_secs(20))
        .map_err(show)?;
    let before=SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    assert!(matches!(resident.borrow_checked([0;16],profile),Err(AuthorityError::Identity)));
    {
        let authority=resident.borrow_checked([92;16],profile).map_err(show)?;
        authority.check_mutation().map_err(show)?;
        assert_eq!(SavedSourceStamp::observe(&authority.borrow_controlled_snapshot().map_err(show)?),before);
    }
    assert!(resident.parts.owner.is_some());
    assert_eq!(SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),before);
    resident.parts.frozen=true;
    assert!(matches!(resident.borrow_checked([92;16],profile),Err(AuthorityError::Frozen)));
    assert!(resident.parts.owner.is_some());
    Ok(())
}

use ironleaf_host::{candidate_bootstrap::{CandidateBootstrap, BootstrapLimits, BootstrapSpec, MAXIMUM_BOOTSTRAP_BYTES},
    candidate_chunk::{CandidateChunkLimits, FiniteCandidateChunkLimits, CHUNK_CELLS, FINITE_CHUNK_COMPARISONS},
    diagnostic_connection::{BoundedConnection, DiagnosticProgress}, gameplay_slice::{GameplaySliceLimits, MenuWireDeclaration},
    survival_projection::FiniteSurvivalBindings};
use ironleaf_integration::{actors::ActorState, edit_owner::ChunkEditor, flat_initialization::FlatContext,
    fractional_survival::{ControlledSurvivalConfig, ControlledMiningRules}, mining_progress::MiningTiming,
    section_projection::{StateMapping, ProjectionCredits}, survival_resources::{SurvivalResourceProfile, MaterialUnits}};
use ironleaf_java::{configuration::ConfigurationLimits, configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_frame::CandidateConfigurationPayload, configuration_nested::{self, NestedLimits},
    driver::{CandidateTransport, BoundedTransport, ReadResult, WriteResult, TransportFault},
    gameplay::{self, GameplayLimits, ServerboundGameplay, PlayerAction, UseItemOn},
    gameplay_inventory::{self, InventoryLimits, InventoryStack, ContainerContentEnvelope},
    teleport::{self, TeleportAccept, TeleportLimits}};
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_sim::{crafting::{RecipeRules, SurvivalItems}, inventory::{Inventory, ItemId}};
use ironleaf_wire::{frame::{FrameLimits, encode_uncompressed, decode_uncompressed}, primitive::encode_varint};
use std::{cell::RefCell, rc::Rc, collections::VecDeque};
type Connection<'a> = BoundedConnection<Script,ResidentAuthority<'a>>;
fn position(x:i32,y:i32,z:i32)->BlockPos{BlockPos{x,y,z}}
fn earned_resident()->Result<ResidentSurvivalSession,String>{
    let items=SurvivalItems{log:ItemId(101),planks:ItemId(102),stick:ItemId(103),table:ItemId(104),
        cobblestone:ItemId(105),wooden_pickaxe:ItemId(106),stone_pickaxe:ItemId(107)};
    let profile=SurvivalResourceProfile::new(items,[0,10,11,12,13,14].map(BlockState),RecipeRules::new(11,19,23).map_err(show)?,64)
        .map_err(show)?.with_protected_solid(BlockState(99)).map_err(show)?;
    let timing=MiningTiming::new(1,1).map_err(show)?;
    let config=ControlledSurvivalConfig::new(profile).with_mining(ControlledMiningRules{
        log:timing,wooden_stone:timing,stone_stone:timing,pickup_delay:0});
    let context=FlatContext{dimension_id:0,biome_id:0,minimum_y:0,maximum_y:15};
    let protected:Vec<_>=(0..16).flat_map(|x|(0..16).map(move |z|(LocalBlockPos{x,y:0,z},BlockState(99)))).collect();
    let mut entries=protected.clone();
    entries.extend([(1,1,2),(1,2,2),(2,1,1)].map(|(x,y,z)|(LocalBlockPos{x,y,z},BlockState(10))));
    entries.extend([(3,1,2),(3,2,2),(3,1,3),(3,1,1)].map(|(x,y,z)|(LocalBlockPos{x,y,z},BlockState(11))));
    entries.sort_by_key(|entry|entry.0);
    let editor=ChunkEditor::new(ironleaf_world::ChunkSnapshot{position:ChunkPos{x:0,z:0},default_state:BlockState(0),entries},4096).map_err(show)?;
    let mut owner=FractionalSurvival::new_controlled(editor,ActorState{position:position(2,1,2),inventory:Inventory::new(41,41,64).map_err(show)?},context,config).map_err(show)?;
    let motion=MotionProfile::new(0.42,0.08,0.98,1.2).map_err(show)?;owner.enable_motion(motion).map_err(show)?;
    let owner=SliceHost::from_controlled_owner(owner).map_err(|_|"controlled adoption")?
        .with_policy(ironleaf_session_policy::SessionPolicy::Railway60).map_err(show)?;
    let (_,template)=saved_stamp_tests::fixture()?;
    let policy=SurvivalSessionPolicy::try_new(TrustedBridgeInput{world_id:[91;16],identity:[92;16],rule_binding:[93;16],
        config,context,chunk:ChunkPos{x:0,z:0},source_budget:MaterialUnits{wood:24,stone:4}},&protected,template.limits,Some(motion)).map_err(show)?;
    assert_eq!(owner.borrow_controlled_snapshot().map_err(show)?.resources().source,MaterialUnits{wood:24,stone:4});
    ResidentSurvivalSession::adopt_initial(store()?,owner,policy,Instant::now()+Duration::from_secs(20)).map_err(show)
}
fn inventory_limits()->InventoryLimits{InventoryLimits{maximum_payload_bytes:512}}
fn exchange()->Result<ConfigurationExchange,String>{
    let nbt=ironleaf_nbt::NbtLimits{maximum_bytes:512,maximum_depth:8,maximum_tags:64,maximum_collection_length:64,maximum_string_bytes:256};
    let limits=ExchangeLimits{frame:FrameLimits{maximum_body_bytes:1024,maximum_length_prefix_bytes:3},
        simple:ConfigurationLimits{maximum_payload_bytes:1024,maximum_rest_bytes:1024,maximum_cookie_bytes:512,maximum_list_entries:64},
        nested:NestedLimits{maximum_payload_bytes:1024,maximum_entries:64,maximum_text_bytes:512,maximum_nbt_bytes:512,maximum_nbt_nodes:64,maximum_work_units:100000,nbt},
        maximum_plan_frames:32,maximum_queued_bytes:1024,maximum_inbound_frames:64,maximum_validation_work:1048576};
    let packet=configuration_nested::decode_clientbound(7,&[1,b'r',1,1,b'a',1,10,0],limits.nested).map_err(show)?;
    ConfigurationExchange::new(&[CandidateConfigurationPayload::Nested(packet)],limits).map_err(show)
}
#[derive(Default)]
struct Trace{incoming:VecDeque<Vec<u8>>,output:Vec<u8>,write_cap:usize,fail_writes:bool,eof:bool,actions:usize,play:usize}
struct Script(Rc<RefCell<Trace>>);
impl CandidateTransport for Script{
    fn read(&mut self,to:&mut[u8])->Result<ReadResult,TransportFault>{
        let mut trace=self.0.borrow_mut();let Some(mut bytes)=trace.incoming.pop_front()else{return Ok(if trace.eof {ReadResult::Eof}else{ReadResult::Pending})};
        let n=to.len().min(bytes.len()).min(3);to[..n].copy_from_slice(&bytes[..n]);bytes.drain(..n);
        if !bytes.is_empty(){trace.incoming.push_front(bytes);}Ok(ReadResult::Bytes(n))
    }
    fn write(&mut self,bytes:&[u8])->Result<WriteResult,TransportFault>{
        let mut trace=self.0.borrow_mut();if trace.fail_writes{return Err(TransportFault)}
        let n=bytes.len().min(trace.write_cap);if n==0{return Ok(WriteResult::Pending)}
        trace.output.extend_from_slice(&bytes[..n]);Ok(WriteResult::Bytes(n))
    }
}
impl BoundedTransport for Script{
    fn begin_play(&mut self)->Result<(),TransportFault>{self.0.borrow_mut().play+=1;Ok(())}
    fn before_action(&mut self)->Result<(),TransportFault>{self.0.borrow_mut().actions+=1;Ok(())}
}
fn pump(connection:&mut Connection<'_>)->Result<(),String>{
    for _ in 0..4096{
        if matches!(connection.poll().map_err(show)?,DiagnosticProgress::Pending)
            &&connection.diagnostics().buffered_input_bytes==0&&connection.observation().pending_output_bytes==0
            &&connection.bootstrap().gameplay().queued_outputs()==0{return Ok(())}
    }Err(format!("bounded controlled framed pump exhausted: {:?}, {:?}", connection.observation(),connection.diagnostics()))
}
fn inject(connection:&mut Connection<'_>,trace:&Rc<RefCell<Trace>>,id:i32,payload:&[u8])->Result<(),String>{
    trace.borrow_mut().incoming.push_back(encode_uncompressed(id,payload,FrameLimits{maximum_body_bytes:4096,maximum_length_prefix_bytes:5}).map_err(show)?);
    pump(connection).map_err(|error|format!("frame {id}: {error}"))
}
fn connect(resident:&mut ResidentSurvivalSession)->Result<(Connection<'_>,Rc<RefCell<Trace>>),String>{
    let profile=resident.shared_snapshot().map_err(show)?.config().profile();
    let states:Vec<_>=[0,10,11,12,13,14,99].map(|state|StateMapping{state:BlockState(state),external_id:state as i32}).into();
    let bindings=FiniteSurvivalBindings::new(profile,[101,102,103,104,105,106,107],&states).map_err(show)?;
    let authority=resident.borrow_checked([92;16],ironleaf_session_policy::SessionPolicy::Railway60).map_err(show)?;
    let bootstrap=CandidateBootstrap::new_controlled_motion(authority,bindings,MenuWireDeclaration::new(0x7e,0x7f,0x13,9).map_err(show)?,
        BootstrapSpec{player_id:1,seed:0,sea_level:0},BootstrapLimits{maximum_bytes:MAXIMUM_BOOTSTRAP_BYTES,
            chunk:CandidateChunkLimits{maximum_output_bytes:131072,maximum_cells:CHUNK_CELLS,maximum_comparisons:196608},
            gameplay:GameplaySliceLimits{gameplay:GameplayLimits{maximum_payload_bytes:64},inventory:inventory_limits()}},
        FiniteCandidateChunkLimits{maximum_output_bytes:131072,maximum_cells:CHUNK_CELLS,maximum_comparisons:FINITE_CHUNK_COMPARISONS},
        &mut ProjectionCredits{cells:CHUNK_CELLS,comparisons:FINITE_CHUNK_COMPARISONS}).map_err(show)?;
    let trace=Rc::new(RefCell::new(Trace{write_cap:257,..Trace::default()}));
    let mut connection=BoundedConnection::new_bounded(Script(trace.clone()),exchange()?,bootstrap,Instant::now()+Duration::from_secs(77)).map_err(show)?;
    pump(&mut connection)?;inject(&mut connection,&trace,7,&[0])?;inject(&mut connection,&trace,3,&[])?;
    inject(&mut connection,&trace,0x0b,&1f32.to_be_bytes())?;inject(&mut connection,&trace,0x2c,&[])?;
    let pending=connection.bootstrap().gameplay().pending_teleport().ok_or("initial position")?;
    let ack=teleport::encode_accept(TeleportAccept{id:pending.id(),position:pending.position(),yaw:0.0,pitch:0.0},TeleportLimits{maximum_payload_bytes:80}).map_err(show)?;
    inject(&mut connection,&trace,teleport::ACCEPT_ID,ack.as_bytes())?;
    assert!(connection.bootstrap().ready_for_actions());assert_eq!(trace.borrow().play,1);
    Ok((connection,trace))
}
fn content(trace:&Rc<RefCell<Trace>>)->Result<ContainerContentEnvelope,String>{
    let trace=trace.borrow();let mut bytes=&trace.output[..];let mut latest=None;
    while !bytes.is_empty(){let frame=decode_uncompressed(bytes,FrameLimits{maximum_body_bytes:262144,maximum_length_prefix_bytes:5}).map_err(show)?.ok_or("partial server frame")?;
        if frame.id==0x12{latest=Some(gameplay_inventory::decode_container_content(frame.payload,inventory_limits()).map_err(show)?);}
        bytes=&bytes[frame.consumed..];}
    latest.ok_or("no inventory content".into())
}
fn varint(bytes:&mut Vec<u8>,value:i32){let(encoded,n)=encode_varint(value);bytes.extend_from_slice(&encoded[..n]);}
fn hashed(bytes:&mut Vec<u8>,stack:Option<InventoryStack>){
    let Some(stack)=stack else{bytes.push(0);return};bytes.push(1);varint(bytes,stack.item_id);varint(bytes,i32::from(stack.count));
    varint(bytes,i32::from(stack.damage.is_some()));if let Some(damage)=stack.damage{varint(bytes,3);bytes.extend_from_slice(&ironleaf_java::play_inventory_request::damage_hash(damage).to_be_bytes());}varint(bytes,0);
}
fn item(id:i32,count:u8)->Option<InventoryStack>{Some(InventoryStack{item_id:id,count,damage:None})}
fn click(connection:&mut Connection<'_>,trace:&Rc<RefCell<Trace>>,slot:i16,button:i8,mode:i32,
    edits:&[(usize,Option<InventoryStack>)],cursor:Option<InventoryStack>)->Result<Vec<u8>,String>{
    let before=content(trace)?;let mut expected=before.content.clone();for &(slot,stack)in edits{expected.slots[slot]=stack;}expected.carried=cursor;
    let mut bytes=Vec::new();varint(&mut bytes,before.container_id);varint(&mut bytes,before.content.state_id);bytes.extend_from_slice(&slot.to_be_bytes());bytes.push(button as u8);varint(&mut bytes,mode);
    let changed:Vec<_>=before.content.slots.iter().zip(expected.slots).enumerate().filter(|(_, (a,b))|**a!=*b).map(|(slot,(_,stack))|(slot,stack)).collect();
    varint(&mut bytes,changed.len()as i32);for(slot,stack)in changed{bytes.extend_from_slice(&(slot as i16).to_be_bytes());hashed(&mut bytes,stack);}hashed(&mut bytes,cursor);
    inject(connection,trace,0x12,&bytes)?;let actual=content(trace)?;
    assert_eq!(actual.container_id,before.container_id);assert_eq!(actual.content.slots,expected.slots,"click slot{slot} mode{mode}");assert_eq!(actual.content.carried,cursor);
    Ok(bytes)
}
fn gameplay(connection:&mut Connection<'_>,trace:&Rc<RefCell<Trace>>,value:ServerboundGameplay)->Result<(),String>{
    let payload=gameplay::encode_serverbound(&value,GameplayLimits{maximum_payload_bytes:64}).map_err(show)?;
    inject(connection,trace,value.id(),payload.as_bytes())
}
fn mine(connection:&mut Connection<'_>,trace:&Rc<RefCell<Trace>>,target:BlockPos,sequence:&mut i32)->Result<(),String>{
    let packed=ironleaf_java::packed_position::pack(target.x,target.y,target.z).map_err(show)?;
    *sequence+=1;gameplay(connection,trace,ServerboundGameplay::Action(PlayerAction{action:0,packed_position:packed,face:1,sequence:*sequence}))?;
    connection.tick().map_err(show)?;pump(connection)?;
    *sequence+=1;gameplay(connection,trace,ServerboundGameplay::Action(PlayerAction{action:3,packed_position:packed,face:1,sequence:*sequence}))?;
    connection.tick().map_err(show)?;pump(connection)?;
    let view=connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?;
    assert_eq!(view.world().block(target).map_err(show)?,BlockState(0));assert!(view.ground().items().is_empty());Ok(())
}
fn place(connection:&mut Connection<'_>,trace:&Rc<RefCell<Trace>>,target:BlockPos,sequence:&mut i32)->Result<(),String>{
    *sequence+=1;gameplay(connection,trace,ServerboundGameplay::UseItemOn(UseItemOn{hand:0,
        packed_position:ironleaf_java::packed_position::pack(target.x,target.y,target.z).map_err(show)?,face:1,relative_hit:[0.5;3],inside:false,world_border_hit:false,sequence:*sequence}))
}
fn close_menu(connection:&mut Connection<'_>,trace:&Rc<RefCell<Trace>>)->Result<(),String>{
    let mut bytes=Vec::new();varint(&mut bytes,content(trace)?.container_id);inject(connection,trace,0x13,&bytes)
}

fn earn_table(connection:&mut Connection<'_>,trace:&Rc<RefCell<Trace>>,sequence:&mut i32)->Result<(),String>{
    for p in [position(1,1,2),position(1,2,2),position(2,1,1)]{mine(connection,trace,p,sequence)?;}
    assert_eq!(content(trace)?.content.slots[36],item(101,3));
    click(connection,trace,36,0,0,&[(36,None)],item(101,3))?;
    click(connection,trace,1,0,0,&[(1,item(101,3)),(0,item(102,4))],None)?;
    for remaining in [2,1,0]{
        click(connection,trace,0,0,0,&[(1,if remaining==0{None}else{item(101,remaining)}),
            (0,if remaining==0{None}else{item(102,4)})],item(102,(3-remaining)*4))?;
    }
    click(connection,trace,36,0,0,&[(36,item(102,12))],None)?;
    // Two planks -> four sticks. Four further planks -> one table.
    click(connection,trace,36,0,0,&[(36,None)],item(102,12))?;
    click(connection,trace,1,1,0,&[(1,item(102,1))],item(102,11))?;
    click(connection,trace,3,1,0,&[(3,item(102,1)),(0,item(103,4))],item(102,10))?;
    click(connection,trace,36,0,0,&[(36,item(102,10))],None)?;
    click(connection,trace,0,0,0,&[(1,None),(3,None),(0,None)],item(103,4))?;
    click(connection,trace,37,0,0,&[(37,item(103,4))],None)?;
    click(connection,trace,36,0,0,&[(36,None)],item(102,10))?;
    for cell in 1..=4 {let mut edits=vec![(cell,item(102,1))];if cell==4{edits.push((0,item(104,1)));}
        click(connection,trace,cell as i16,1,0,&edits,item(102,10-cell as u8))?;}
    click(connection,trace,36,0,0,&[(36,item(102,6))],None)?;
    click(connection,trace,0,0,0,&[(0,None),(1,None),(2,None),(3,None),(4,None)],item(104,1))?;
    click(connection,trace,38,0,0,&[(38,item(104,1))],None)?;
    gameplay(connection,trace,ServerboundGameplay::SelectedSlot(2))?;
    place(connection,trace,position(2,0,3),sequence)?;
    assert_eq!(connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?.world().block(position(2,1,3)).map_err(show)?,BlockState(14));
    Ok(())
}
#[test]
fn framed_empty_inventory_earns_both_pickaxes_builds_and_reconnects_same_resident()->Result<(),String>{
    let mut resident=earned_resident()?;let mut sequence=0;
    let (mut connection,trace)=connect(&mut resident)?;
    assert!(connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?.actor().inventory.slots().iter().all(Option::is_none));
    earn_table(&mut connection,&trace,&mut sequence)?;
    // Empty main hand opens the actual placed table, then consumes a 3x3 recipe.
    place(&mut connection,&trace,position(2,1,3),&mut sequence)?;
    assert!(content(&trace)?.container_id>0);
    click(&mut connection,&trace,37,0,0,&[(37,None)],item(102,6))?;
    for cell in 1..=3{click(&mut connection,&trace,cell,1,0,&[(cell as usize,item(102,1))],item(102,6-cell as u8))?;}
    click(&mut connection,&trace,37,0,0,&[(37,item(102,3))],None)?;
    click(&mut connection,&trace,38,0,0,&[(38,None)],item(103,4))?;
    click(&mut connection,&trace,5,1,0,&[(5,item(103,1))],item(103,3))?;
    click(&mut connection,&trace,8,1,0,&[(8,item(103,1)),(0,item(106,1))],item(103,2))?;
    click(&mut connection,&trace,38,0,0,&[(38,item(103,2))],None)?;
    click(&mut connection,&trace,0,0,0,&[(0,None),(1,None),(2,None),(3,None),(5,None),(8,None)],item(106,1))?;
    click(&mut connection,&trace,40,0,0,&[(40,item(106,1))],None)?;
    close_menu(&mut connection,&trace)?;assert_eq!(content(&trace)?.container_id,0);
    gameplay(&mut connection,&trace,ServerboundGameplay::SelectedSlot(3))?;
    for p in [position(3,1,2),position(3,2,2),position(3,1,3)]{mine(&mut connection,&trace,p,&mut sequence)?;}
    assert_eq!(content(&trace)?.content.slots[38],item(105,3));
    assert_eq!(content(&trace)?.content.slots[39],Some(InventoryStack{item_id:106,count:1,damage:Some(3)}));
    place(&mut connection,&trace,position(2,1,3),&mut sequence)?;
    click(&mut connection,&trace,39,0,0,&[(39,None)],item(105,3))?;
    for cell in 1..=3{click(&mut connection,&trace,cell,1,0,&[(cell as usize,item(105,1))],if cell==3{None}else{item(105,3-cell as u8)})?;}
    click(&mut connection,&trace,38,0,0,&[(38,None)],item(103,2))?;
    click(&mut connection,&trace,5,1,0,&[(5,item(103,1))],item(103,1))?;
    click(&mut connection,&trace,8,1,0,&[(8,item(103,1)),(0,item(107,1))],None)?;
    click(&mut connection,&trace,0,0,0,&[(0,None),(1,None),(2,None),(3,None),(5,None),(8,None)],item(107,1))?;
    click(&mut connection,&trace,41,0,0,&[(41,item(107,1))],None)?;close_menu(&mut connection,&trace)?;
    gameplay(&mut connection,&trace,ServerboundGameplay::SelectedSlot(4))?;
    mine(&mut connection,&trace,position(3,1,1),&mut sequence)?;
    assert_eq!(content(&trace)?.content.slots[37],item(105,1));
    gameplay(&mut connection,&trace,ServerboundGameplay::SelectedSlot(1))?;
    let support=position(2,0,4);let target=position(2,1,4);
    let before_world=connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?.world().capture_projection_source(4096).map_err(show)?;
    place(&mut connection,&trace,support,&mut sequence)?;
    let view=connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?;
    assert_eq!(view.world().block(support).map_err(show)?,BlockState(99));assert_eq!(view.world().block(target).map_err(show)?,BlockState(12));
    let after_world=view.world().capture_projection_source(4096).map_err(show)?;
    assert_eq!(after_world.entries.len(),before_world.entries.len()+1);
    for &(cell,state) in &before_world.entries{assert_eq!(after_world.entries.iter().find(|entry|entry.0==cell).map(|entry|entry.1),Some(state));}
    assert_eq!(view.actor().inventory.slots()[1],None);
    assert_eq!(view.actor().inventory.slots()[2],None);
    assert_eq!(view.actor().inventory.slots()[3].and_then(|stack|stack.wear()).map(|wear|wear.damage()),Some(3));
    assert_eq!(view.actor().inventory.slots()[4].and_then(|stack|stack.wear()).map(|wear|wear.damage()),Some(1));
    let before=SavedSourceStamp::observe(&view);drop(view);
    connection.close();connection.release_closed().map_err(|(_,error)|show(error))?;
    assert!(resident.parts.owner.is_some());assert_eq!(SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),before);
    let (mut reconnected,retrace)=connect(&mut resident)?;
    let view=reconnected.bootstrap().gameplay().controlled_snapshot().map_err(show)?;
    assert_eq!(view.world().capture_projection_source(4096).map_err(show)?,after_world);
    assert_eq!(view.actor().inventory.slots()[2],None);assert_eq!(view.actor().inventory.slots()[0].map(|stack|stack.count()),Some(3));
    assert_eq!(content(&retrace)?.content.slots[40],Some(InventoryStack{item_id:107,count:1,damage:Some(1)}));drop(view);
    reconnected.close();reconnected.release_closed().map_err(|(_,error)|show(error))?;
    // Original checkpoint path: Windows must report unconfirmed directory
    // durability and freeze, rather than fabricate a confirmed reopen proof.
    let checkpoint=resident.checkpoint(Instant::now()+Duration::from_secs(20));
    #[cfg(windows)]{assert!(matches!(checkpoint,Err(SessionError::Unconfirmed)));assert!(resident.is_frozen());}
    #[cfg(not(windows))]{checkpoint.map_err(show)?;}
    Ok(())
}

fn unchanged_click(content:&ContainerContentEnvelope,slot:i16,state:i32)->Vec<u8>{
    let mut bytes=Vec::new();varint(&mut bytes,content.container_id);varint(&mut bytes,state);
    bytes.extend_from_slice(&slot.to_be_bytes());bytes.push(0);varint(&mut bytes,0);varint(&mut bytes,0);hashed(&mut bytes,content.content.carried);bytes
}
#[test]
fn framed_refusal_replay_and_future_state_resync_without_model_mutation()->Result<(),String>{
    let mut resident=earned_resident()?;let(mut connection,trace)=connect(&mut resident)?;
    let initial=SavedSourceStamp::observe(&connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?);
    // Deliberately wrong full prediction: empty hotbar cannot provide a log.
    let before=content(&trace)?;let mut wrong=Vec::new();varint(&mut wrong,0);varint(&mut wrong,before.content.state_id);
    wrong.extend_from_slice(&36i16.to_be_bytes());wrong.push(0);varint(&mut wrong,0);varint(&mut wrong,0);hashed(&mut wrong,item(101,1));
    inject(&mut connection,&trace,0x12,&wrong)?;
    assert_eq!(connection.bootstrap().gameplay().last_inventory_refusal(),Some(ironleaf_host::gameplay_slice::InventoryRefusal::PredictionMismatch));
    assert_eq!(SavedSourceStamp::observe(&connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?),initial);
    let refused=content(&trace)?;assert!(refused.content.state_id>before.content.state_id);
    // A legitimate empty click establishes the original bounded replay key.
    let packet=unchanged_click(&refused,36,refused.content.state_id);inject(&mut connection,&trace,0x12,&packet)?;
    let committed=SavedSourceStamp::observe(&connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?);
    inject(&mut connection,&trace,0x12,&packet)?;
    assert_eq!(connection.bootstrap().gameplay().last_inventory_refusal(),Some(ironleaf_host::gameplay_slice::InventoryRefusal::Replay));
    assert_eq!(SavedSourceStamp::observe(&connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?),committed);
    let current=content(&trace)?;let future=unchanged_click(&current,36,current.content.state_id+10);
    inject(&mut connection,&trace,0x12,&future)?;
    assert_eq!(connection.bootstrap().gameplay().last_inventory_refusal(),Some(ironleaf_host::gameplay_slice::InventoryRefusal::FutureState));
    assert_eq!(SavedSourceStamp::observe(&connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?),committed);
    connection.close();connection.release_closed().map_err(|(_,error)|show(error))?;Ok(())
}
#[test]
fn framed_eof_retains_table_and_cursor_then_recovery_only_withdraws_before_close()->Result<(),String>{
    let mut resident=earned_resident()?;let mut sequence=0;
    let(mut connection,trace)=connect(&mut resident)?;earn_table(&mut connection,&trace,&mut sequence)?;
    place(&mut connection,&trace,position(2,1,3),&mut sequence)?;
    click(&mut connection,&trace,37,0,0,&[(37,None)],item(102,6))?;
    for (index,cell) in [1,2,4,5].into_iter().enumerate(){
        let mut edits=vec![(cell,item(102,1))];if cell==5{edits.push((0,item(104,1)));}
        click(&mut connection,&trace,cell as i16,1,0,&edits,item(102,5-index as u8))?;
    }
    let request=connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?.menu().revision();
    let before=SavedSourceStamp::observe(&connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?);
    trace.borrow_mut().eof=true;for _ in 0..16{if connection.is_closed(){break;}
        match connection.poll(){Ok(_)=>{},Err(ironleaf_host::diagnostic_connection::DiagnosticError::Eof)=>{},Err(error)=>return Err(show(error))}}

    assert!(connection.is_closed());connection.release_closed().map_err(|(_,error)|show(error))?;
    let retained=resident.shared_snapshot().map_err(show)?;
    assert_eq!(retained.context(),ironleaf_integration::fractional_survival::ControlledMenuContext::RetainedTable);
    assert_eq!(retained.menu().revision(),request);assert_eq!(SavedSourceStamp::observe(&retained),before);drop(retained);
    let(mut recovery,retrace)=connect(&mut resident)?;
    let initial=content(&retrace)?;assert!(initial.container_id>0);assert_eq!(initial.content.slots[0],None);
    assert_eq!(initial.content.carried,item(102,2));
    for cell in [1,2,4,5]{assert_eq!(initial.content.slots[cell],item(102,1));}
    // Result extraction, cursor insertion and premature close all preserve
    // retained custody and publish a bounded authoritative recovery snapshot.
    for slot in [0,1]{let body=unchanged_click(&content(&retrace)?,slot,recovery.bootstrap().gameplay().inventory_state());inject(&mut recovery,&retrace,0x12,&body)?;
        assert_eq!(SavedSourceStamp::observe(&recovery.bootstrap().gameplay().controlled_snapshot().map_err(show)?),before);}
    close_menu(&mut recovery,&retrace)?;assert!(content(&retrace)?.container_id>0);
    // Store the retained cursor first: left-clicking an occupied matching
    // input while carrying planks would insert, so recovery correctly refuses.
    click(&mut recovery,&retrace,37,0,0,&[(37,item(102,2))],None)?;
    for (index,cell) in [1,2,4,5].into_iter().enumerate(){
        click(&mut recovery,&retrace,cell,0,1,&[(cell as usize,None),(37,item(102,3+index as u8))],None)?;
    }
    close_menu(&mut recovery,&retrace)?;
    assert_eq!(content(&retrace)?.container_id,0);
    let view=recovery.bootstrap().gameplay().controlled_snapshot().map_err(show)?;
    assert!(view.table().is_empty());assert!(view.menu().cursor().is_none());assert_eq!(view.actor().inventory.slots()[0].map(|stack|stack.count()),Some(6));drop(view);
    recovery.close();recovery.release_closed().map_err(|(_,error)|show(error))?;Ok(())
}

#[test]
fn framed_early_finish_without_delayed_policy_consumes_one_receipt_and_keeps_next_sequence_usable()->Result<(),String>{
    let mut resident=earned_resident()?;let(mut connection,trace)=connect(&mut resident)?;
    let target=position(1,1,2);let packed=ironleaf_java::packed_position::pack(target.x,target.y,target.z).map_err(show)?;
    let initial=SavedSourceStamp::observe(&connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?);
    gameplay(&mut connection,&trace,ServerboundGameplay::Action(PlayerAction{action:0,packed_position:packed,face:1,sequence:1}))?;
    gameplay(&mut connection,&trace,ServerboundGameplay::Action(PlayerAction{action:3,packed_position:packed,face:1,sequence:2}))?;
    assert_eq!(connection.bootstrap().gameplay().pending_ack(),Some(2));
    assert_eq!(SavedSourceStamp::observe(&connection.bootstrap().gameplay().controlled_snapshot().map_err(show)?),initial);
    gameplay(&mut connection,&trace,ServerboundGameplay::Action(PlayerAction{action:0,packed_position:packed,face:1,sequence:3}))?;
    assert_eq!(connection.bootstrap().gameplay().pending_ack(),Some(3));
    connection.tick().map_err(show)?;pump(&mut connection)?;
    gameplay(&mut connection,&trace,ServerboundGameplay::Action(PlayerAction{action:3,packed_position:packed,face:1,sequence:4}))?;
    connection.tick().map_err(show)?;pump(&mut connection)?;
    assert_eq!(content(&trace)?.content.slots[36],item(101,1));
    assert_eq!(trace.borrow().actions,4);
    connection.close();connection.release_closed().map_err(|(_,error)|show(error))?;Ok(())
}
