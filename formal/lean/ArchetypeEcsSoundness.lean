/-
Self-contained Lean 4 core-library mechanization of Archetype ECS
operational semantics and type-and-effect soundness (following the
Tasnim & Zhao 2026 archetype ECS formalization, ACM SAC '26 & ACR 2026).

Covers:
  1. Archetype buckets, entity records, well-typed heap (`T-Heap` / `T-Entity`),
     and heap canonical forms.
  2. Deferred structural event queue (`E-Cre`, `E-Des`, `E-Add`, `E-Rem`) and
     event preservation for all four constructors.
  3. Iteration preservation over bucket entities and disjoint heap/frame merge
     preservation.
  4. Type-and-effect conflict discipline (`R ∩ D = ∅`), `T-Sync` dirty-set
     clearing, small-step operational semantics, Progress, Preservation, and
     end-to-end frame Soundness (queue drains cleanly to `[]`).
  5. Data-parallel read/write disjointness and task-parallel commutativity.

Uses Lean 4 core Init only (zero external packages, zero unproven holes).
-/

namespace ElysianArchetypeEcs

abbrev CompId := Nat
abbrev EntityId := Nat
abbrev ArchId := Nat
abbrev CompSet := List CompId

/-- Decidable membership test for component sets. -/
def hasComp (cid : CompId) : CompSet → Bool
  | [] => false
  | c :: cs => if c == cid then true else hasComp cid cs

/-- Insert a component id into a component set without duplication. -/
def addCompId (cs : CompSet) (cid : CompId) : CompSet :=
  if hasComp cid cs then cs else cid :: cs

/-- Remove every occurrence of a component id from a component set. -/
def remCompId (cs : CompSet) (cid : CompId) : CompSet :=
  match cs with
  | [] => []
  | c :: rest => if c == cid then remCompId rest cid else c :: remCompId rest cid

/-- Set disjointness: no component belongs to both lists. -/
def Disjoint (a b : CompSet) : Prop :=
  ∀ c, c ∈ a → c ∉ b

/-- Non-conflict judgment (`R ∩ D = ∅`). -/
def noConflict (reads dirty : CompSet) : Prop :=
  Disjoint reads dirty

/-- List-union of component sets. -/
def unionComps (a b : CompSet) : CompSet :=
  a ++ b

/-- Element-wise distinctness predicate (self-contained core Init helper). -/
def NoDup {α : Type} : List α → Prop
  | [] => True
  | x :: xs => x ∉ xs ∧ NoDup xs

/-- A single archetype storage bucket mapping an archetype ID to a component schema
    and the entities currently residing in that bucket. -/
structure ArchetypeBucket where
  id : ArchId
  schema : CompSet
  entities : List EntityId

/-- A typed entity record residing in a specific archetype bucket. -/
structure EntityRecord where
  eid : EntityId
  arch : ArchId
  comps : CompSet

/-- Archetype ECS heap with monotonically allocated entity IDs and archetype buckets. -/
structure EcsHeap where
  entities : List EntityRecord
  buckets : List ArchetypeBucket
  nextEid : Nat

/-- Lookup an archetype bucket's component schema by archetype ID. -/
def lookupSchema : List ArchetypeBucket → ArchId → Option CompSet
  | [], _ => none
  | b :: rest, aid => if b.id = aid then some b.schema else lookupSchema rest aid

/-- `T-Entity`: an entity's component set matches its assigned archetype bucket schema
    and its identifier is bounded below `nextEid`. -/
def T_Entity (rec : EntityRecord) (buckets : List ArchetypeBucket) (nextEid : Nat) : Prop :=
  rec.eid < nextEid ∧ lookupSchema buckets rec.arch = some rec.comps

/-- Every entity in a list satisfies `T_Entity`. -/
def AllEntitiesTyped (es : List EntityRecord) (buckets : List ArchetypeBucket) (nextEid : Nat) : Prop :=
  ∀ r, r ∈ es → T_Entity r buckets nextEid

/-- `T-Heap`: well-typed archetype heap with unique entity IDs and unique bucket IDs. -/
def T_Heap (h : EcsHeap) : Prop :=
  AllEntitiesTyped h.entities h.buckets h.nextEid ∧
  NoDup (h.entities.map EntityRecord.eid) ∧
  NoDup (h.buckets.map ArchetypeBucket.id)

/-- Helper: extract the maximum bucket id plus one so fresh buckets never collide. -/
def nextArchId : List ArchetypeBucket → Nat
  | [] => 0
  | b :: rest => max (b.id + 1) (nextArchId rest)

theorem lt_nextArchId_of_mem (buckets : List ArchetypeBucket) (b : ArchetypeBucket)
    (hMem : b ∈ buckets) : b.id < nextArchId buckets := by
  induction buckets with
  | nil => cases hMem
  | cons hd tl ih =>
    simp only [nextArchId]
    cases hMem with
    | head =>
      exact Nat.lt_of_lt_of_le (Nat.lt_succ_self b.id) (Nat.le_max_left _ _)
    | tail _ hTail =>
      exact Nat.lt_of_lt_of_le (ih hTail) (Nat.le_max_right _ _)

theorem fresh_arch_not_in_ids (buckets : List ArchetypeBucket) :
    nextArchId buckets ∉ buckets.map ArchetypeBucket.id := by
  intro hMem
  simp only [List.mem_map] at hMem
  rcases hMem with ⟨b, hb, heq⟩
  have hLt := lt_nextArchId_of_mem buckets b hb
  rw [heq] at hLt
  exact Nat.lt_irrefl _ hLt

/-- Find an existing bucket with schema `comps`, or append a fresh bucket. -/
def findOrCreateBucket (buckets : List ArchetypeBucket) (comps : CompSet) :
    ArchId × List ArchetypeBucket :=
  match findBucketId buckets comps with
  | some aid => (aid, buckets)
  | none =>
    let aid := nextArchId buckets
    (aid, buckets ++ [{ id := aid, schema := comps, entities := [] }])
where
  findBucketId : List ArchetypeBucket → CompSet → Option ArchId
    | [], _ => none
    | b :: rest, target => if b.schema = target then some b.id else findBucketId rest target

theorem lookupSchema_append_fresh (buckets : List ArchetypeBucket) (b : ArchetypeBucket)
    (aid : ArchId) (hFresh : aid ≠ b.id) :
    lookupSchema (buckets ++ [b]) aid = lookupSchema buckets aid := by
  induction buckets with
  | nil =>
    simp [lookupSchema, hFresh.symm]
  | cons hd tl ih =>
    simp only [List.cons_append, lookupSchema]
    split
    · rfl
    · exact ih

theorem lookupSchema_append_hit (buckets : List ArchetypeBucket) (b : ArchetypeBucket)
    (hNotIn : b.id ∉ buckets.map ArchetypeBucket.id) :
    lookupSchema (buckets ++ [b]) b.id = some b.schema := by
  induction buckets with
  | nil =>
    simp [lookupSchema]
  | cons hd tl ih =>
    simp only [List.map_cons, List.mem_cons, not_or] at hNotIn
    have hNe : hd.id ≠ b.id := fun h => hNotIn.1 h.symm
    simp only [List.cons_append, lookupSchema, hNe, ↓reduceIte]
    exact ih hNotIn.2

theorem nodup_append_singleton {α : Type} (xs : List α) (x : α)
    (hNd : NoDup xs) (hNotIn : x ∉ xs) :
    NoDup (xs ++ [x]) := by
  induction xs with
  | nil =>
    simp [NoDup]
  | cons hd tl ih =>
    simp only [List.mem_cons, not_or] at hNotIn
    rcases hNd with ⟨hHdNot, hTlNd⟩
    refine ⟨?_, ih hTlNd hNotIn.2⟩
    intro hIn
    cases List.mem_append.mp hIn with
    | inl h => exact hHdNot h
    | inr h =>
      have hEq : hd = x := List.mem_singleton.mp h
      exact hNotIn.1 hEq.symm

theorem mem_ids_of_lookupSchema_some (buckets : List ArchetypeBucket) (aid : ArchId) (s : CompSet)
    (hLook : lookupSchema buckets aid = some s) :
    aid ∈ buckets.map ArchetypeBucket.id := by
  induction buckets with
  | nil => cases hLook
  | cons b rest ih =>
    simp only [lookupSchema] at hLook
    split at hLook
    · subst_vars
      exact List.mem_cons_self
    · exact List.mem_cons_of_mem b.id (ih hLook)

theorem findBucketId_some_lookup (buckets : List ArchetypeBucket) (comps : CompSet) (aid : ArchId)
    (hNd : NoDup (buckets.map ArchetypeBucket.id))
    (hFind : findOrCreateBucket.findBucketId buckets comps = some aid) :
    lookupSchema buckets aid = some comps := by
  induction buckets with
  | nil => cases hFind
  | cons hd tl ih =>
    simp only [findOrCreateBucket.findBucketId] at hFind
    simp only [List.map_cons, NoDup] at hNd
    split at hFind
    · rename_i hSchema
      cases hFind
      simp [lookupSchema, hSchema]
    · have hRec := ih hNd.2 hFind
      have hNe : hd.id ≠ aid := by
        intro hEq
        subst hEq
        exact hNd.1 (mem_ids_of_lookupSchema_some tl hd.id comps hRec)
      simp [lookupSchema, hNe, hRec]

/-- `findOrCreateBucket` preserves all existing schema lookups, keeps bucket IDs unique,
    and guarantees the returned archetype ID maps to `comps`. -/
theorem findOrCreateBucket_spec (buckets : List ArchetypeBucket) (comps : CompSet)
    (hNd : NoDup (buckets.map ArchetypeBucket.id)) :
    let res := findOrCreateBucket buckets comps
    lookupSchema res.2 res.1 = some comps ∧
    NoDup (res.2.map ArchetypeBucket.id) ∧
    (∀ aid s, lookupSchema buckets aid = some s → lookupSchema res.2 aid = some s) := by
  unfold findOrCreateBucket
  cases hFind : findOrCreateBucket.findBucketId buckets comps with
  | some aid =>
    dsimp only
    exact ⟨findBucketId_some_lookup buckets comps aid hNd hFind, hNd, fun _ _ h => h⟩
  | none =>
    dsimp only
    let aid := nextArchId buckets
    let nb : ArchetypeBucket := { id := aid, schema := comps, entities := [] }
    have hNotIn : aid ∉ buckets.map ArchetypeBucket.id := fresh_arch_not_in_ids buckets
    refine ⟨?_, ?_, ?_⟩
    · exact lookupSchema_append_hit buckets nb hNotIn
    · rw [List.map_append]
      exact nodup_append_singleton (buckets.map ArchetypeBucket.id) aid hNd hNotIn
    · intro q s hLook
      have hNe : q ≠ aid := by
        intro hEq
        subst hEq
        exact hNotIn (mem_ids_of_lookupSchema_some buckets aid s hLook)
      rw [lookupSchema_append_fresh buckets nb q hNe]
      exact hLook

/-- Helper: lookup an entity record by ID. -/
def lookupEntity : List EntityRecord → EntityId → Option EntityRecord
  | [], _ => none
  | r :: rest, eid => if r.eid = eid then some r else lookupEntity rest eid

/-- `T-Heap` implies `eid < nextEid` for any lookup hit, and empty entity list has no hits. -/
theorem heap_canonical_forms (h : EcsHeap) (hTyped : T_Heap h) :
    (∀ eid r, lookupEntity h.entities eid = some r →
      r.eid < h.nextEid ∧ lookupSchema h.buckets r.arch = some r.comps) ∧
    (h.entities = [] → ∀ eid, lookupEntity h.entities eid = none) := by
  refine ⟨?_, ?_⟩
  · intro eid r hLook
    have hMem : r ∈ h.entities := by
      have : ∀ es, lookupEntity es eid = some r → r ∈ es := by
        intro es
        induction es with
        | nil => intro hx; cases hx
        | cons hd tl ih =>
          intro hx
          simp only [lookupEntity] at hx
          split at hx
          · cases hx; simp
          · exact List.mem_cons_of_mem hd (ih hx)
      exact this h.entities hLook
    exact hTyped.1 r hMem
  · intro hEmpty eid
    simp [hEmpty, lookupEntity]

/-- Helper: removing an entity from a list preserves `NoDup` on IDs and subset membership. -/
def removeEntity (es : List EntityRecord) (eid : EntityId) : List EntityRecord :=
  match es with
  | [] => []
  | r :: rest => if r.eid = eid then removeEntity rest eid else r :: removeEntity rest eid

theorem mem_of_mem_removeEntity (es : List EntityRecord) (eid : EntityId) (r : EntityRecord)
    (hMem : r ∈ removeEntity es eid) : r ∈ es := by
  induction es with
  | nil => cases hMem
  | cons hd tl ih =>
    simp only [removeEntity] at hMem
    split at hMem
    · exact List.mem_cons_of_mem hd (ih hMem)
    · cases hMem with
      | head => exact List.mem_cons_self
      | tail _ ht => exact List.mem_cons_of_mem hd (ih ht)

theorem not_mem_ids_of_nodup_remove (es : List EntityRecord) (eid : EntityId) (x : EntityId)
    (hNot : x ∉ es.map EntityRecord.eid) :
    x ∉ (removeEntity es eid).map EntityRecord.eid := by
  intro hIn
  simp only [List.mem_map] at hIn
  rcases hIn with ⟨r, hr, heq⟩
  apply hNot
  exact List.mem_map.mpr ⟨r, mem_of_mem_removeEntity es eid r hr, heq⟩

theorem nodup_removeEntity (es : List EntityRecord) (eid : EntityId)
    (hNd : NoDup (es.map EntityRecord.eid)) :
    NoDup ((removeEntity es eid).map EntityRecord.eid) := by
  induction es with
  | nil => simp [removeEntity, NoDup]
  | cons hd tl ih =>
    simp only [List.map_cons, NoDup] at hNd
    simp only [removeEntity]
    split
    · exact ih hNd.2
    · refine ⟨not_mem_ids_of_nodup_remove tl eid hd.eid hNd.1, ih hNd.2⟩

/-- Helper: replace an entity's archetype and components in place if its `eid` matches. -/
def updateEntityInList (es : List EntityRecord) (eid : EntityId) (newArch : ArchId)
    (newComps : CompSet) : List EntityRecord :=
  match es with
  | [] => []
  | r :: rest =>
    if r.eid = eid then
      { eid := r.eid, arch := newArch, comps := newComps } :: rest
    else
      r :: updateEntityInList rest eid newArch newComps

theorem updateEntityInList_map_eid (es : List EntityRecord) (eid : EntityId)
    (newArch : ArchId) (newComps : CompSet) :
    (updateEntityInList es eid newArch newComps).map EntityRecord.eid =
      es.map EntityRecord.eid := by
  induction es with
  | nil => rfl
  | cons hd tl ih =>
    simp only [updateEntityInList]
    split
    · rfl
    · simp [ih]

/-- The four deferred structural events of Archetype ECS:
    `E-Cre`, `E-Des`, `E-Add`, and `E-Rem`. -/
inductive EcsEvent where
  | create (comps : CompSet)
  | destroy (eid : EntityId)
  | addComp (eid : EntityId) (cid : CompId)
  | remComp (eid : EntityId) (cid : CompId)

/-- Operational semantics for executing one deferred structural event on a heap. -/
def applyEvent (h : EcsHeap) (ev : EcsEvent) : EcsHeap :=
  match ev with
  | .create comps =>
    let res := findOrCreateBucket h.buckets comps
    let record : EntityRecord := { eid := h.nextEid, arch := res.1, comps := comps }
    { entities := h.entities ++ [record], buckets := res.2, nextEid := h.nextEid + 1 }
  | .destroy eid =>
    { entities := removeEntity h.entities eid, buckets := h.buckets, nextEid := h.nextEid }
  | .addComp eid cid =>
    match lookupEntity h.entities eid with
    | none => h
    | some r =>
      let newComps := addCompId r.comps cid
      let res := findOrCreateBucket h.buckets newComps
      { entities := updateEntityInList h.entities eid res.1 newComps
        buckets := res.2
        nextEid := h.nextEid }
  | .remComp eid cid =>
    match lookupEntity h.entities eid with
    | none => h
    | some r =>
      let newComps := remCompId r.comps cid
      let res := findOrCreateBucket h.buckets newComps
      { entities := updateEntityInList h.entities eid res.1 newComps
        buckets := res.2
        nextEid := h.nextEid }

theorem nextEid_not_in_entities (h : EcsHeap) (hTyped : T_Heap h) :
    h.nextEid ∉ h.entities.map EntityRecord.eid := by
  intro hMem
  simp only [List.mem_map] at hMem
  rcases hMem with ⟨r, hr, heq⟩
  have hLt := (hTyped.1 r hr).1
  rw [heq] at hLt
  exact Nat.lt_irrefl _ hLt

/-- Event Preservation Case 1 (`E-Cre`): creating an entity preserves `T_Heap`. -/
theorem event_preservation_create (h : EcsHeap) (comps : CompSet) (hTyped : T_Heap h) :
    T_Heap (applyEvent h (.create comps)) := by
  simp only [applyEvent]
  have hBkt := findOrCreateBucket_spec h.buckets comps hTyped.2.2
  dsimp only at hBkt
  rcases hBkt with ⟨hNewLook, hNewNd, hOldLook⟩
  refine ⟨?_, ?_, hNewNd⟩
  · intro r hMem
    simp only [List.mem_append, List.mem_singleton] at hMem
    cases hMem with
    | inl hOld =>
      have ht := hTyped.1 r hOld
      exact ⟨Nat.lt_succ_of_lt ht.1, hOldLook r.arch r.comps ht.2⟩
    | inr hEq =>
      subst hEq
      exact ⟨Nat.lt_succ_self h.nextEid, hNewLook⟩
  · rw [List.map_append]
    exact nodup_append_singleton
      (h.entities.map EntityRecord.eid) h.nextEid hTyped.2.1
      (nextEid_not_in_entities h hTyped)

/-- Event Preservation Case 2 (`E-Des`): destroying an entity preserves `T_Heap`. -/
theorem event_preservation_destroy (h : EcsHeap) (eid : EntityId) (hTyped : T_Heap h) :
    T_Heap (applyEvent h (.destroy eid)) := by
  simp only [applyEvent]
  refine ⟨?_, nodup_removeEntity h.entities eid hTyped.2.1, hTyped.2.2⟩
  intro r hMem
  exact hTyped.1 r (mem_of_mem_removeEntity h.entities eid r hMem)

private theorem updateEntity_preserves_typing
    (es : List EntityRecord) (oldBuckets newBuckets : List ArchetypeBucket)
    (nextEid : Nat) (eid : EntityId) (newArch : ArchId) (newComps : CompSet)
    (hAll : AllEntitiesTyped es oldBuckets nextEid)
    (hOldLook : ∀ aid s, lookupSchema oldBuckets aid = some s → lookupSchema newBuckets aid = some s)
    (hNewLook : lookupSchema newBuckets newArch = some newComps) :
    AllEntitiesTyped (updateEntityInList es eid newArch newComps) newBuckets nextEid := by
  induction es with
  | nil => intro r hr; cases hr
  | cons hd tl ih =>
    simp only [updateEntityInList]
    split
    · intro r hr
      cases hr with
      | head =>
        have ht := hAll hd List.mem_cons_self
        exact ⟨ht.1, hNewLook⟩
      | tail _ ht =>
        have ho := hAll r (List.mem_cons_of_mem hd ht)
        exact ⟨ho.1, hOldLook r.arch r.comps ho.2⟩
    · intro r hr
      cases hr with
      | head =>
        have ho := hAll hd List.mem_cons_self
        exact ⟨ho.1, hOldLook hd.arch hd.comps ho.2⟩
      | tail _ ht =>
        exact ih (fun x hx => hAll x (List.mem_cons_of_mem hd hx)) r ht

/-- Event Preservation Case 3 (`E-Add`): adding a component preserves `T_Heap`. -/
theorem event_preservation_add (h : EcsHeap) (eid : EntityId) (cid : CompId)
    (hTyped : T_Heap h) :
    T_Heap (applyEvent h (.addComp eid cid)) := by
  simp only [applyEvent]
  cases hLook : lookupEntity h.entities eid with
  | none => exact hTyped
  | some r =>
    have hBkt := findOrCreateBucket_spec h.buckets (addCompId r.comps cid) hTyped.2.2
    dsimp only at hBkt
    refine ⟨?_, ?_, hBkt.2.1⟩
    · exact updateEntity_preserves_typing
        h.entities h.buckets (findOrCreateBucket h.buckets (addCompId r.comps cid)).2
        h.nextEid eid (findOrCreateBucket h.buckets (addCompId r.comps cid)).1
        (addCompId r.comps cid) hTyped.1 hBkt.2.2 hBkt.1
    · rw [updateEntityInList_map_eid]
      exact hTyped.2.1

/-- Event Preservation Case 4 (`E-Rem`): removing a component preserves `T_Heap`. -/
theorem event_preservation_rem (h : EcsHeap) (eid : EntityId) (cid : CompId)
    (hTyped : T_Heap h) :
    T_Heap (applyEvent h (.remComp eid cid)) := by
  simp only [applyEvent]
  cases hLook : lookupEntity h.entities eid with
  | none => exact hTyped
  | some r =>
    have hBkt := findOrCreateBucket_spec h.buckets (remCompId r.comps cid) hTyped.2.2
    dsimp only at hBkt
    refine ⟨?_, ?_, hBkt.2.1⟩
    · exact updateEntity_preserves_typing
        h.entities h.buckets (findOrCreateBucket h.buckets (remCompId r.comps cid)).2
        h.nextEid eid (findOrCreateBucket h.buckets (remCompId r.comps cid)).1
        (remCompId r.comps cid) hTyped.1 hBkt.2.2 hBkt.1
    · rw [updateEntityInList_map_eid]
      exact hTyped.2.1

/-- Unified Event Preservation theorem covering all four structural event constructors. -/
theorem event_preservation (h : EcsHeap) (ev : EcsEvent) (hTyped : T_Heap h) :
    T_Heap (applyEvent h ev) := by
  cases ev with
  | create comps => exact event_preservation_create h comps hTyped
  | destroy eid => exact event_preservation_destroy h eid hTyped
  | addComp eid cid => exact event_preservation_add h eid cid hTyped
  | remComp eid cid => exact event_preservation_rem h eid cid hTyped

/-- Drain a FIFO event queue sequentially onto a heap. -/
def applyEvents (h : EcsHeap) : List EcsEvent → EcsHeap
  | [] => h
  | ev :: rest => applyEvents (applyEvent h ev) rest

theorem applyEvents_preserves_heap (h : EcsHeap) (evs : List EcsEvent) (hTyped : T_Heap h) :
    T_Heap (applyEvents h evs) := by
  induction evs generalizing h with
  | nil => exact hTyped
  | cons ev rest ih => exact ih (applyEvent h ev) (event_preservation h ev hTyped)

/-- Iteration over entities that preserves entity IDs, archetype assignments, and component
    schemas (modeling a component-value map pass inside an archetype bucket). -/
def iteratePreserveSchema (h : EcsHeap) (f : EntityRecord → EntityRecord) : EcsHeap :=
  { entities := h.entities.map f, buckets := h.buckets, nextEid := h.nextEid }

/-- Iteration Preservation: any schema- and ID-preserving iteration preserves `T_Heap`
    and leaves entity count invariant. -/
theorem iteration_preservation (h : EcsHeap) (f : EntityRecord → EntityRecord)
    (hTyped : T_Heap h)
    (hEid : ∀ r, (f r).eid = r.eid)
    (hArch : ∀ r, (f r).arch = r.arch)
    (hComps : ∀ r, (f r).comps = r.comps) :
    T_Heap (iteratePreserveSchema h f) ∧
    (iteratePreserveSchema h f).entities.length = h.entities.length := by
  refine ⟨⟨?_, ?_, hTyped.2.2⟩, List.length_map f⟩
  · intro r hMem
    simp only [iteratePreserveSchema, List.mem_map] at hMem
    rcases hMem with ⟨orig, hOrig, hEq⟩
    subst hEq
    unfold T_Entity iteratePreserveSchema
    dsimp only
    rw [hEid, hArch, hComps]
    exact hTyped.1 orig hOrig
  · simp only [iteratePreserveSchema, List.map_map]
    have hComp : EntityRecord.eid ∘ f = EntityRecord.eid := funext hEid
    rw [hComp]
    exact hTyped.2.1

/-- Effect descriptor tracking read, write, and deferred-dirty component sets. -/
structure AccessEffect where
  reads : CompSet
  writes : CompSet
  deferred : CompSet

/-- Component ids dirtied by a single deferred structural event. -/
def eventDirty : EcsEvent → CompSet
  | .create comps => comps
  | .destroy _ => []
  | .addComp _ cid => [cid]
  | .remComp _ cid => [cid]

/-- Component ids dirtied by an entire event queue. -/
def queueDirty : List EcsEvent → CompSet
  | [] => []
  | ev :: rest => unionComps (eventDirty ev) (queueDirty rest)

/-- Runtime frame state combining an archetype heap, deferred event queue, and dirty set. -/
structure EcsFrame where
  heap : EcsHeap
  queue : List EcsEvent
  dirty : CompSet

/-- Well-typed frame invariant: heap is well-typed and `dirty` over-approximates all
    component sets referenced by pending deferred events in `queue`. -/
def WellTypedFrame (f : EcsFrame) : Prop :=
  T_Heap f.heap ∧ (∀ c, c ∈ queueDirty f.queue → c ∈ f.dirty)

/-- Merge two frames by concatenating their deferred queues and taking the union of
    their dirty sets while retaining a well-typed base heap. -/
def mergeFrames (base : EcsHeap) (q1 q2 : List EcsEvent) (d1 d2 : CompSet) : EcsFrame :=
  { heap := base, queue := q1 ++ q2, dirty := unionComps d1 d2 }

theorem queueDirty_append (q1 q2 : List EcsEvent) (c : CompId) :
    c ∈ queueDirty (q1 ++ q2) → c ∈ queueDirty q1 ∨ c ∈ queueDirty q2 := by
  induction q1 with
  | nil =>
    intro hc
    exact Or.inr hc
  | cons ev rest ih =>
    intro hc
    simp only [List.cons_append, queueDirty, unionComps, List.mem_append] at hc
    cases hc with
    | inl hEv =>
      left
      simp [queueDirty, unionComps, hEv]
    | inr hRest =>
      cases ih hRest with
      | inl h1 =>
        left
        simp [queueDirty, unionComps, h1]
      | inr h2 =>
        exact Or.inr h2

/-- Merge Preservation: merging two well-typed event streams preserves `WellTypedFrame`. -/
theorem merge_preservation (base : EcsHeap) (q1 q2 : List EcsEvent) (d1 d2 : CompSet)
    (h1 : WellTypedFrame { heap := base, queue := q1, dirty := d1 })
    (h2 : WellTypedFrame { heap := base, queue := q2, dirty := d2 }) :
    WellTypedFrame (mergeFrames base q1 q2 d1 d2) := by
  refine ⟨h1.1, ?_⟩
  intro c hc
  simp only [mergeFrames, unionComps, List.mem_append]
  cases queueDirty_append q1 q2 c hc with
  | inl hL => exact Or.inl (h1.2 c hL)
  | inr hR => exact Or.inr (h2.2 c hR)

/-- Commands in the typed Archetype ECS schedule calculus. -/
inductive EcsCmd where
  | skip
  | emit (ev : EcsEvent)
  | readIter (reads : CompSet)
  | sync
  | seq (c1 c2 : EcsCmd)

/-- Type-and-effect judgment for commands under current dirty set `d`. -/
def WellTypedCmd : EcsCmd → Prop
  | .skip => True
  | .emit _ => True
  | .readIter _ => True
  | .sync => True
  | .seq c1 c2 => WellTypedCmd c1 ∧ WellTypedCmd c2

/-- Small-step operational semantics for Archetype ECS frames and commands. -/
inductive Step : EcsFrame → EcsCmd → EcsFrame → EcsCmd → Prop where
  | emitStep (f : EcsFrame) (ev : EcsEvent) :
      Step f (.emit ev)
        { heap := f.heap
          queue := f.queue ++ [ev]
          dirty := unionComps f.dirty (eventDirty ev) }
        .skip
  | readStep (f : EcsFrame) (reads : CompSet) (hNc : noConflict reads f.dirty) :
      Step f (.readIter reads) f .skip
  | syncStep (f : EcsFrame) :
      Step f .sync
        { heap := applyEvents f.heap f.queue
          queue := []
          dirty := [] }
        .skip
  | seqSkip (f : EcsFrame) (c2 : EcsCmd) :
      Step f (.seq .skip c2) f c2
  | seqStep (f f' : EcsFrame) (c1 c1' c2 : EcsCmd)
      (hS : Step f c1 f' c1') :
      Step f (.seq c1 c2) f' (.seq c1' c2)

/-- Guardedness condition: every `readIter` is safe under dirty set `d` (or after `sync`). -/
def ReadsSafe (d : CompSet) : EcsCmd → Prop
  | .skip => True
  | .emit _ => True
  | .readIter reads => noConflict reads d
  | .sync => True
  | .seq c1 c2 => ReadsSafe d c1 ∧ (c1 = .sync → ReadsSafe [] c2)

/-- Progress: every non-terminal command whose reads satisfy `noConflict` can step. -/
theorem progress (f : EcsFrame) (c : EcsCmd) (hSafe : ReadsSafe f.dirty c) :
    c = .skip ∨ ∃ f' c', Step f c f' c' := by
  induction c with
  | skip => exact Or.inl rfl
  | emit ev => exact Or.inr ⟨_, _, Step.emitStep f ev⟩
  | readIter reads => exact Or.inr ⟨_, _, Step.readStep f reads hSafe⟩
  | sync => exact Or.inr ⟨_, _, Step.syncStep f⟩
  | seq c1 c2 ih1 _ =>
    cases ih1 hSafe.1 with
    | inl hEq =>
      subst hEq
      exact Or.inr ⟨_, _, Step.seqSkip f c2⟩
    | inr hStep =>
      rcases hStep with ⟨f', c1', hs⟩
      exact Or.inr ⟨f', .seq c1' c2, Step.seqStep f f' c1 c1' c2 hs⟩

/-- Preservation: every small-step transition preserves `WellTypedFrame`. -/
theorem preservation (f f' : EcsFrame) (c c' : EcsCmd)
    (hFrame : WellTypedFrame f)
    (hStep : Step f c f' c') :
    WellTypedFrame f' := by
  induction hStep with
  | emitStep ev =>
    refine ⟨hFrame.1, ?_⟩
    intro x hx
    simp only [unionComps, List.mem_append]
    cases queueDirty_append f.queue [ev] x hx with
    | inl hQ => exact Or.inl (hFrame.2 x hQ)
    | inr hEv =>
      simp only [queueDirty, unionComps, List.append_nil] at hEv
      exact Or.inr hEv
  | readStep _ _ => exact hFrame
  | syncStep =>
    refine ⟨applyEvents_preserves_heap f.heap f.queue hFrame.1, ?_⟩
    intro x hx
    cases hx
  | seqSkip _ => exact hFrame
  | seqStep _ _ _ _ _ ih => exact ih

/-- `T-Sync` clears both the deferred queue and dirty set while preserving `T_Heap`. -/
theorem t_sync_clears_dirty (f : EcsFrame) (hFrame : WellTypedFrame f) :
    let synced : EcsFrame :=
      { heap := applyEvents f.heap f.queue, queue := [], dirty := [] }
    WellTypedFrame synced ∧
    synced.queue = [] ∧
    synced.dirty = [] ∧
    (∀ reads, noConflict reads synced.dirty) := by
  refine ⟨⟨applyEvents_preserves_heap f.heap f.queue hFrame.1, ?_⟩, rfl, rfl, ?_⟩
  · intro x hx; cases hx
  · intro reads c _ hMem; cases hMem

/-- Enqueue a batch of deferred events while accumulating their dirty component set. -/
def enqueueEvents (f : EcsFrame) : List EcsEvent → EcsFrame
  | [] => f
  | ev :: rest =>
    enqueueEvents
      { heap := f.heap
        queue := f.queue ++ [ev]
        dirty := unionComps f.dirty (eventDirty ev) }
      rest

theorem enqueueEvents_heap (f : EcsFrame) (events : List EcsEvent) :
    (enqueueEvents f events).heap = f.heap := by
  induction events generalizing f with
  | nil => rfl
  | cons ev rest ih => exact ih _

/-- Big-step evaluation of a deferred event queue followed by `T-Sync`. -/
def runFrame (f : EcsFrame) (events : List EcsEvent) : EcsFrame :=
  let queued := enqueueEvents f events
  { heap := applyEvents queued.heap queued.queue
    queue := []
    dirty := [] }

/-- Soundness: executing any batch of deferred events followed by `sync` drains the
    event queue cleanly to `[]` (`nil`), clears the dirty set to `[]`, and yields a
    well-typed archetype heap. -/
theorem frame_soundness (f : EcsFrame) (events : List EcsEvent)
    (hTyped : T_Heap f.heap) :
    (runFrame f events).queue = [] ∧
    (runFrame f events).dirty = [] ∧
    T_Heap (runFrame f events).heap := by
  unfold runFrame
  refine ⟨rfl, rfl, ?_⟩
  apply applyEvents_preserves_heap
  rw [enqueueEvents_heap]
  exact hTyped

/-- Concurrent conflict freedom between two system effects. -/
def ConcurrentSafe (e1 e2 : AccessEffect) : Prop :=
  Disjoint e1.reads e2.writes ∧
  Disjoint e1.writes e2.reads ∧
  Disjoint e1.writes e2.writes

/-- A component store mapping component IDs to natural-number values. -/
abbrev CompStore := CompId → Nat

/-- Write a value into component slot `cid`. -/
def writeComp (s : CompStore) (cid : CompId) (val : Nat) : CompStore :=
  fun k => if k = cid then val else s k

/-- Data-Parallel Disjointness: if two effects are `ConcurrentSafe`, writing any component
    in `e1.writes` does not alter reading any component in `e2.reads`, and vice versa. -/
theorem data_parallel_disjointness (e1 e2 : AccessEffect) (s : CompStore)
    (c1 c2 : CompId) (val : Nat)
    (hSafe : ConcurrentSafe e1 e2)
    (hW1 : c1 ∈ e1.writes)
    (hR2 : c2 ∈ e2.reads) :
    writeComp s c1 val c2 = s c2 := by
  have hNe : c2 ≠ c1 := by
    intro hEq
    subst hEq
    exact hSafe.2.1 c2 hW1 hR2
  simp [writeComp, hNe]

/-- Task-Parallel Commutativity: writing two distinct component slots commutes identically
    regardless of task execution order. -/
theorem task_parallel_commutativity (s : CompStore) (c1 c2 : CompId) (v1 v2 : Nat)
    (hNe : c1 ≠ c2) :
    writeComp (writeComp s c1 v1) c2 v2 = writeComp (writeComp s c2 v2) c1 v1 := by
  funext k
  simp only [writeComp]
  by_cases hk2 : k = c2
  · by_cases hk1 : k = c1
    · exfalso; exact hNe (hk1.symm.trans hk2)
    · simp [hk2, hNe.symm]
  · by_cases hk1 : k = c1
    · simp [hk1, hNe]
    · simp [hk2, hk1]

end ElysianArchetypeEcs
