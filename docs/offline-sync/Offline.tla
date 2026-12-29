----------------------------- MODULE Offline -----------------------------
EXTENDS Naturals, Sequences, FiniteSets, TLC
D == {1,2}
Ops == 1..4
Owner(i) == IF i <= 2 THEN 1 ELSE 2
Prev(i) == IF i \in {2,4} THEN i-1 ELSE 0
\* Create, stop, competing edit of version 1, delete after edit.
Base(i) == <<0,1,1,2>>[i]
VARIABLES accepted, queue, done, up, net, req, reply, receipts, history,
          removed, view, stable
v == <<accepted,queue,done,up,net,req,reply,receipts,history,removed,view,stable>>
Applied == {history[j] : j \in DOMAIN history}
Dead == 4 \in Applied
Server == IF removed THEN <<5>> ELSE history
Init ==
 /\ accepted = {} /\ queue = {} /\ done = {}
 /\ up = D /\ net = FALSE /\ stable = FALSE
 /\ req = {} /\ reply = {}
 /\ receipts = [i \in Ops |-> "none"]
 /\ history = <<>> /\ removed = FALSE /\ view = [d \in D |-> <<>>]
Enqueue(i) ==
 /\ Owner(i) \in up /\ i \notin accepted
 /\ Prev(i) \in accepted \cup {0}
 /\ accepted' = accepted \cup {i} /\ queue' = queue \cup {i}
 /\ UNCHANGED <<done,up,net,req,reply,receipts,history,removed,view,stable>>
Send(i) ==
 /\ net /\ Owner(i) \in up /\ i \in queue /\ Prev(i) \notin queue
 /\ req' = req \cup {i}
 /\ UNCHANGED <<accepted,queue,done,up,net,reply,receipts,history,removed,view,stable>>
Result(i) ==
 IF removed THEN "removed"
 ELSE IF Dead \/ Len(history) # Base(i)
         \/ (Prev(i) # 0 /\ Prev(i) \notin Applied)
      THEN "conflict" ELSE "ok"
Deliver(i) ==
 /\ net /\ i \in req
 /\ LET r == IF receipts[i] = "none" THEN Result(i) ELSE receipts[i]
    IN /\ receipts' = [receipts EXCEPT ![i] = r]
       /\ history' = IF receipts[i] = "none" /\ r = "ok"
                     THEN Append(history,i) ELSE history
 /\ req' \in {req,req \ {i}}
 /\ reply' = reply \cup ({i} \cap queue)
 /\ UNCHANGED <<accepted,queue,done,up,net,removed,view,stable>>
Ack(i) ==
 /\ net /\ Owner(i) \in up /\ i \in reply
 /\ req' = IF req \cap done = {} THEN req ELSE req \ {i}
 /\ done' = done \cup {i} /\ queue' = queue \ {i}
 /\ reply' = reply \ {i}
 /\ UNCHANGED <<accepted,up,net,receipts,history,removed,view,stable>>
Pull(d) ==
 /\ net /\ d \in up /\ view' = [view EXCEPT ![d] = Server]
 /\ UNCHANGED <<accepted,queue,done,up,net,req,reply,receipts,history,removed,stable>>
Fault ==
 /\ ~stable
 /\ \/ /\ net' = ~net /\ UNCHANGED <<up,req,reply>>
    \/ /\ \E d \in D : up' = IF d \in up THEN up \ {d} ELSE up \cup {d}
       /\ reply' = {} /\ UNCHANGED <<net,req>>
    \/ /\ req' = {} /\ UNCHANGED <<net,up,reply>>
    \/ /\ reply' = {} /\ UNCHANGED <<net,up,req>>
 /\ UNCHANGED <<accepted,queue,done,receipts,history,removed,view,stable>>
Recover ==
 /\ ~stable /\ stable' = TRUE /\ net' = TRUE /\ up' = D
 /\ UNCHANGED <<accepted,queue,done,req,reply,receipts,history,removed,view>>
Remove ==
 /\ ~removed /\ removed' = TRUE
 /\ UNCHANGED <<accepted,queue,done,up,net,req,reply,receipts,history,view,stable>>
Next == Fault \/ Recover \/ Remove \/ (\E d \in D : Pull(d))
        \/ (\E i \in Ops : Enqueue(i) \/ Send(i) \/ Deliver(i) \/ Ack(i))
Spec == Init /\ [][Next]_v /\ WF_v(Recover)
        /\ (\A d \in D : WF_v(Pull(d)))
        /\ (\A i \in Ops : WF_v(Send(i)) /\ WF_v(Deliver(i)) /\ WF_v(Ack(i)))
Durable == accepted = queue \cup done /\ queue \cap done = {}
           /\ \A i \in done : receipts[i] # "none"
ExactlyOnce == Cardinality(Applied) = Len(history)
               /\ Applied = {i \in Ops : receipts[i] = "ok"}
Versioned == \A j \in DOMAIN history : Base(history[j]) = j-1
Ordered == \A i \in Ops : receipts[i] # "none" => Prev(i) \in done \cup {0}
Deleted == Dead => history[Len(history)] = 4
Frozen == [][removed => history' = history]_v
Resolves == \A i \in Ops : (i \in queue) ~> (i \in done)
Converges == <>[](\A d \in D : view[d] = Server /\ queue = {})
=============================================================================
