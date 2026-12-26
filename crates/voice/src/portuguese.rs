// SPDX-License-Identifier: GPL-3.0-only

//! How Brazilian Portuguese is read, by rules of our own. They write a pronunciation close to that of São Paulo, with TI
//! and DI as "tchi" and "dji", and a strong R at the end of a syllable.

use crate::rules::Rules;

/// One line for each letter from A to Z, where a letter with an accent is under its plain one. See [`crate::rules`] for
/// how a rule is written.
pub(crate) static RULES: Rules = [
    "[ÃE]=AX-NV-YX [ÃO]=AX-NV-WX [Ã]=AX-NV [AM]_=AX-NV-WX [AM]^=AX-NV [ÂM]^=AX-NV [A]NH=AX [AN]^=AX-NV [ÂN]^=AX-NV \
     [AN]_=AX-NV [Â]=AX [A]INH=AA [AI]=AY [ÁI]=AY [AU]=AW [ÁU]=AW [AL]^=AW [AL]_=AW [Á]=AA [À]=AA [A]%=AX [A]=AA",
    "[B]_=B-IY [B]=B",
    "[Ç]=S [CH]=SH [CC]+=K-S [CÇ]=K-S [C]+=S [C]_=K-IY [CK]=K [C]=K",
    "[D]I=J [D]Í=J [DE]%=J-IY [D]_=J-IY [D]=D",
    "[ÉU]=EH-WX [ÉI]=EH-YX [ÊM]_=EC-NV-YX [ÉM]_=EC-NV-YX [ÊN]^=EC-NV [ÊM]^=EC-NV [É]=EH [Ê]=EC [EM]_=EC-NV-YX \
     [EN]S_=EC-NV-YX _[EM]^=IY-NV _[EN]^=IY-NV [EM]^=EC-NV [E]NH=EC [EN]^=EC-NV [EN]_=EC-NV [EI]=EY [EU]=EC-WX \
     _[EX]#=EC-Z [EL]_=EH-WX [EL]^=EH-WX [ERR]A%=EH-HH [E]RT=EH [E]LA%=EH [E]RO%=EH [E]CA%=EH [E]GA%=EH [E]VE%=EH \
     [E]TE%=EH [E]STA%=EH [E]SSA%=EH [E]%=IY [E]=EC",
    "[F]_=F-IY [F]=F",
    "[GUE]%=G-IY [GU]+=G [GU]#=G-W [GÜ]=G-W [G]+=ZH [G]_=G-IY [G]=G",
    "[H]=",
    "[IM]_=IY-NV [IM]^=IY-NV [ÍM]^=IY-NV [I]NH=IY [IN]^=IY-NV [ÍN]^=IY-NV [IN]_=IY-NV [IU]=IY-WX [IL]_=IY-WX \
     #[I]#=Y [I]=IY [Í]=IY",
    "[J]=ZH",
    "[K]=K",
    "[LH]=L-Y [LL]=L [L]^=WX [L]_=WX [L]=L",
    "[M]=M",
    "[NH]=NV-Y [N]=N",
    "[ÕE]=OC-NV-YX [Õ]=OC-NV [OM]_=OC-NV [OM]^=OC-NV [ÔM]^=OC-NV [O]NH=OC [ON]^=OC-NV [ÔN]^=OC-NV [ON]_=OC-NV \
     [ÓI]=AO-YX [OI]=OY [OU]=OW [ÔU]=OW [OL]_=AO-WX [OL]^=OC-WX [Ó]=AO [Ô]=OC [O]RA%=AO [O]TA%=AO [O]DE%=AO \
     [O]LA%=AO [O]VA%=AO [O]VE%=AO [O]RTE%=AO [O]RTA%=AO [O]STA%=AO [O]SSA%=AO [O]SSO%=AO [O]JE%=OC [O]%=UH [O]=OC",
    "[PH]=F [P]_=P-IY [P]=P",
    "[QUE]%=K-IY [QU]+=K [QU]=K-W [Q]=K",
    "_[R]=HH [RR]=HH N[R]=HH L[R]=HH S[R]=HH [R]#=DX [R]=RX",
    "[SS]=S [SH]=SH [SC]+=S [SÇ]=S TRAN[S]#=Z #[S]#=Z [S].=Z [S]=S",
    "[T]I=CH [T]Í=CH [TE]%=CH-IY [TCH]=CH [T]_=CH-IY [TH]=T [T]=T",
    "[UM]_=UW-NV [UM]^=UW-NV [ÚM]^=UW-NV [U]NH=UW [UN]^=UW-NV [ÚN]^=UW-NV [UI]=UW-YX [UL]_=UW-WX [U]=UW [Ú]=UW \
     [Ü]=W",
    "[V]=V",
    "[W]=W",
    "[XC]+=S [X]P=S [X]T=S [X]C=S TÁ[X]I=K-S FI[X]=K-S FLE[X]=K-S PRÓ[X]=S MÁ[X]IM=S [X]_=K-S [X]=SH",
    "[Y]=IY",
    "[Z]_=S [Z]=Z",
];
