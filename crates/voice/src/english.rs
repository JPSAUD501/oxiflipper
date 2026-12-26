// SPDX-License-Identifier: GPL-3.0-only

//! How English is read. Most of the rules are those of NRL Report 7948, "Automatic Translation of English Text to
//! Phonetics by Means of Letter-to-Sound Rules" (Elovitz, Johnson, McHugh and Shore, 1976), a work of the government
//! of the United States, in the form that John A. Wasser gave to the public domain in 1985. The words that are written
//! whole are our own.

use crate::rules::Rules;

/// One line for each letter from A to Z. See [`crate::rules`] for how a rule is written.
pub(crate) static RULES: Rules = [
    "_[ABOUT]=AX-B-AW-T _[ABOVE]=AX-B-AH-V _[AGREE]=AX-G-R-IY _[ALREADY]=AO-L-R-EH-D-IY _[ALWAYS]=AO-L-W-EY-Z \
     _[AMERIC]=AX-M-EH-R-IH-K _[ANOTHER]=AX-N-AH-DH-ER _[APPLE]=AE-P-AX-L _[ACC]=AX-K _[ATTACK]=AX-T-AE-K \
     [ATARI]=AX-T-AA-R-IY _[AGO]=AX-G-OW _[ACR]=AX-K-R _[ALLOW]=AX-L-AW [ANSWER]=AE-N-S-ER [AREA]=EH-R-IY-AX \
     [ACCESS]=AE-K-S-EH-S #:[ANCE]=AX-N-S #:[ANT]=AX-N-T #:[ARY]_=EH-R-IY [A]_=AX _[ARE]_=AA-R _[AR]O=AX-R \
     [AR]#=EH-R ^[AS]#=EY-S [A]WA=AX [AW]=AO _:[ANY]=EH-N-IY [A]^+#=EY #:[ALLY]=AX-L-IY _[AL]#=AX-L \
     [AGAIN]=AX-G-EH-N #:[AG]E=IH-J [A]^+:#=AE _:[A]^+_=EY [A]^%=EY _[ARR]=AX-R [ARR]=AE-R _:[AR]_=AA-R \
     [AR]_=ER [AR]=AA-R [AIR]=EH-R [AI]=EY [AY]=EY [AU]=AO #:[AL]_=AX-L #:[ALS]_=AX-L-Z [ALK]=AO-K [AL]^=AO-L \
     _:[ABLE]=EY-B-AX-L [ABLE]=AX-B-AX-L [ANG]+=EY-N-J [A]=AE",
    "_[BECAUSE]=B-IH-K-AO-Z _[BEEN]=B-IH-N [BREAK]=B-R-EY-K [BUSINESS]=B-IH-Z-N-EH-S [BUSY]=B-IH-Z-IY \
     [BYE]=B-AY [BROWS]=B-R-AW-Z [BROWN]=B-R-AW-N [BEAUTI]=B-Y-UW-T-IH [BEAUTY]=B-Y-UW-T-IY _[BE]^#=B-IH \
     [BEING]=B-IY-IH-NG _[BOTH]_=B-OW-TH _[BUS]#=B-IH-Z [BUIL]=B-IH-L [B]=B",
    "[CHECK]=CH-EH-K [CHILDREN]=CH-IH-L-D-R-EH-N [CITY]=S-IH-T-IY [COMMODORE]=K-AA-M-AX-D-AO-R \
     [COMPANY]=K-AH-M-P-AX-N-IY _[COMP]=K-AX-M-P [COUNTR]=K-AH-N-T-R [CUSTOM]=K-AH-S-T-AX-M \
     [CREAT]=K-R-IY-EY-T [COLL]=K-AA-L [CONTROL]=K-AX-N-T-R-OW-L [COMMENT]=K-AA-M-EH-N-T [COMMON]=K-AA-M-AX-N \
     _[COMM]=K-AX-M [CATEG]=K-AE-T-AX-G [CHINA]=CH-AY-N-AX _[CON]D=K-AX-N _[CON]S=K-AX-N _[CON]N=K-AX-N \
     _[CH]^=K ^E[CH]=K [CH]=CH _S[CI]#=S-AY [CI]A=SH [CI]O=SH [CI]EN=SH [C]+=S [CK]=K [COM]%=K-AH-M [C]=K",
    "[DONE]_=D-AH-N _[DR]_=D-AA-K-T-ER [DOWN]=D-AW-N [DOUBLE]=D-AH-B-AX-L [DIFFER]=D-IH-F-ER #:[DED]_=D-IH-D \
     .E[D]_=D #:^E[D]_=T _[DE]^#=D-IH _[DO]_=D-UW _[DOES]=D-AH-Z _[DOING]=D-UW-IH-NG _[DOW]=D-AW [DU]A=J-UW \
     [D]=D",
    "[EALTH]=EH-L-TH [EARCH]=ER-CH [EARLY]=ER-L-IY [EARTH]=ER-TH [EATHER]=EH-DH-ER [EIGHTH]=EY-T-TH _[EMAIL]=IY-M-EY-L \
     _[ENGL]=IH-NG-G-L [EXAMPLE]=EH-G-Z-AE-M-P-AX-L _[E]QU=IH #:[ENT]=AX-N-T #:[ENCE]=AX-N-S #:[EL]_=AX-L \
     #:[ELS]_=AX-L-Z #:[EN]_=AX-N #:[EM]_=AX-M #:[EMS]_=AX-M-Z [EVERY]=EH-V-R-IY [ELEVEN]=IH-L-EH-V-AX-N \
     #:[E]_= ':^[E]_= _:[E]_=IY #[ED]_=D #:[E]D_= [EV]ER=EH-V [E]^%=IY [ERI]#=IY-R-IY [ERI]=EH-R-IH \
     #:[ER]#=ER [ER]#=EH-R [ER]=ER _[EVEN]=IY-V-EH-N #:[E]W= @[EW]=UW [EW]=Y-UW [E]O=IY #:&[ES]_=IH-Z \
     #:[E]S_= #:[ELY]_=L-IY #:[EMENT]=M-EH-N-T [EFUL]=F-UH-L [EE]=IY [EARN]=ER-N _[EAR]^=ER [EAD]=EH-D \
     #:[EA]_=IY-AX [EA]SU=EH [EA]=IY [EIGH]=EY [EI]=IY _[EYE]=AY [EY]=IY [EU]=Y-UW [E]=EH",
    "[FATHER]=F-AA-DH-ER [FOOD]=F-UW-D [FRIEND]=F-R-EH-N-D _[FROM]_=F-R-AH-M [FINAL]=F-AY-N-AX-L \
     [FLIPPER]=F-L-IH-P-ER [FOURTH]=F-AO-R-TH [FUL]=F-UH-L [F]=F",
    "[GIRL]=G-ER-L _[GOOD]=G-UH-D _[GET]=G-EH-T [GALL]=G-AE-L [GLOBAL]=G-L-OW-B-AX-L _[GO]=G-OW [GIV]=G-IH-V \
     _[G]I^=G [GE]T=G-EH SU[GGES]=G-J-EH-S [GG]=G _B#[G]=G [G]+=J [GREAT]=G-R-EY-T #[GH]= [G]=G",
    "_[HAS]_=HH-AE-Z [HEART]=HH-AA-R-T _[HIS]_=HH-IH-Z [HOTEL]=HH-OW-T-EH-L [HOUSE]=HH-AW-S _[HI]_=HH-AY \
     [HUMAN]=HH-Y-UW-M-AX-N [HELLO]=HH-EH-L-OW [HISTORY]=HH-IH-S-T-ER-IY _[HAV]=HH-AE-V _[HERE]=HH-IY-R \
     _[HOUR]=AW-ER [HOW]=HH-AW [H]#=HH [H]=",
    "_[I]'=AY _[IS]_=IH-Z [ISLAND]=AY-L-AX-N-D [IGHT]=AY-T #:^[IES]_=IY-Z [ILE]_=AY-L \
     _[IN]=IH-N _[I]_=AY [IN]D=AY-N [IER]=IY-ER #:R[IED]=IY-D [IED]_=AY-D [IEN]=IY-EH-N [IE]T=AY-EH _:[I]%=AY \
     [I]%=IY [IE]=IY [I]^+:#=IH [IR]#=AY-R [IZ]%=AY-Z [IS]%=AY-Z [I]D%=AY +^[I]^+=IH [I]T%=AY #:^[I]^+=IH \
     [I]^+=AY [IR]=ER [IGH]=AY [ILD]=AY-L-D [IGN]_=AY-N [IGN]^=AY-N [IGN]%=AY-N [IQUE]=IY-K [I]=IH",
    "[JULY]=J-UW-L-AY [J]=J",
    "[KING]=K-IH-NG _[K]N= [K]=K",
    "[LAUGH]=L-AE-F [LISTEN]=L-IH-S-EH-N [LIVE]=L-IH-V [LIVING]=L-IH-V-IH-NG [LATE]_=L-EY-T [LATER]=L-EY-T-ER \
     [LOGO]=L-OW-G-OW [LIBR]=L-AY-B-R [LITTLE]=L-IH-T-AX-L _[LOG]=L-AA-G [LEGAL]=L-IY-G-AX-L [LO]C#=L-OW \
     L[L]= #:^[L]%=AX-L [LEAD]=L-IY-D [L]=L",
    "[MACHINE]=M-AX-SH-IY-N [MATE]=M-EY-T [MONEY]=M-AH-N-IY [MONTH]=M-AH-N-TH _[MR]_=M-IH-S-T-ER \
     _[MRS]_=M-IH-S-IH-Z _[MS]_=M-IH-Z [MICRO]=M-AY-K-R-OW [MAJOR]=M-EY-J-ER [MEDIA]=M-IY-D-IY-AX \
     [MARKET]=M-AA-R-K-EH-T [MOBILE]=M-OW-B-AX-L [MODEL]=M-AA-D-AX-L [MANY]=M-EH-N-IY #:[MENT]=M-AX-N-T \
     [MEMOR]=M-EH-M-ER [MUSIC]=M-Y-UW-Z-IH-K [MOV]=M-UW-V [M]=M",
    "[NATIONAL]=N-AE-SH-AX-N-AX-L [NOTHING]=N-AH-TH-IH-NG [NUMBER]=N-AH-M-B-ER [NINTH]=N-AY-N-TH \
     [NOVEM]=N-OW-V-EH-M E[NG]+=N-J [NG]R=NG-G [NG]#=NG-G [NGL]%=NG-G-AX-L [NG]=NG [NK]=NG-K _[NOW]_=N-AW \
     [N]=N",
    "_[OK]_=OW-K-EY _[OH]_=OW [OPEN]=OW-P-AX-N #:^[ORY]_=ER-IY #:^[ORIES]_=ER-IY-Z [OARD]=AO-R-D \
     [OST]_=AO-S-T #:[O]_=OW #:[OS]_=OW-Z [OF]_=AX-V [OROUGH]=ER-OW #:[OR]_=ER #:[ORS]_=ER-Z [OR]=AO-R \
     _[ONE]=W-AH-N [OW]=OW _[OVER]=OW-V-ER [OV]=AH-V [O]^%=OW [O]^EN=OW [O]^I#=OW [OL]D=OW-L [OUGHT]=AO-T \
     [OUGH]=AH-F _[OU]=AW H[OU]S#=AW [OUS]=AX-S [OUR]=AO-R [OULD]=UH-D ^[OU]^L=AH [OUP]=UW-P [OU]=AW [OY]=OY \
     [OING]=OW-IH-NG [OI]=OY [OOR]=AO-R [OOK]=UH-K [OOD]=UH-D [OO]=UW [O]E=OW [O]_=OW [OA]=OW \
     _[ONLY]=OW-N-L-IY _[ONCE]=W-AH-N-S [ON'T]=OW-N-T C[O]N=AA [O]NG=AO _:^[O]N=AH I[ON]=AX-N #:[ON]_=AX-N \
     #^[ON]=AX-N [O]ST_=OW [OF]^=AO-F [OTHER]=AH-DH-ER [OSS]_=AO-S #:^[OM]=AH-M [O]=AA",
    "[PEOPLE]=P-IY-P-AX-L [PHOTO]=F-OW-T-OW [POS]T=P-OW-S [PRETTY]=P-R-IH-T-IY _[PROF]_=P-R-AX-F-EH-S-ER \
     [PROGRAM]=P-R-OW-G-R-AE-M [PRIVA]=P-R-AY-V-AX [PROBLEM]=P-R-AA-B-L-AX-M [PREVIOUS]=P-R-IY-V-IY-AX-S \
     [PROFILE]=P-R-OW-F-AY-L [PERSON]=P-ER-S-AX-N [PERCENT]=P-ER-S-EH-N-T _[PROFESS]=P-R-AX-F-EH-S [PH]=F \
     [PEOP]=P-IY-P [POW]=P-AW [PUT]_=P-UH-T [P]=P",
    "[QUALIT]=K-W-AA-L-IH-T [QUAR]=K-W-AO-R [QU]=K-W [Q]=K",
    "[RADIO]=R-EY-D-IY-OW [READ]=R-IY-D [REALLY]=R-IH-L-IY [REGIST]=R-EH-J-IH-S-T [RESOUR]=R-IY-S-AO-R \
     [RESEARCH]=R-IY-S-ER-CH [REPLY]=R-IH-P-L-AY [READY]=R-EH-D-IY _[RE]^#=R-IY [R]=R",
    "[SAYS]=S-EH-Z [SECOND]=S-EH-K-AX-N-D [SPEAK]=S-P-IY-K [STUDI]ED=S-T-AH-D-IY [STUDI]ES=S-T-AH-D \
     [STUDY]=S-T-AH-D-IY [SURE]=SH-UH-R [SHALL]=SH-AE-L [SYSTEM]=S-IH-S-T-AX-M [SERIES]=S-IH-R-IY-Z \
     [SOFTWARE]=S-AO-F-T-W-EH-R [SEVEN]=S-EH-V-AX-N [SELECT]=S-AX-L-EH-K-T [SH]=SH #[SION]=ZH-AX-N \
     [SOME]=S-AH-M #[SUR]#=ZH-ER [SUR]#=SH-ER #[SU]#=ZH-UW #[SSU]#=SH-UW #[SED]_=Z-D #[S]#=Z [SAID]=S-EH-D \
     ^[SION]=SH-AX-N [S]S= .[S]_=Z #:.E[S]_=Z #:^##[S]_=Z #:^#[S]_=S U[S]_=S _:#[S]_=Z _[SCH]=S-K [S]C+= \
     #[SM]=Z-M #[SN]'=Z-AX-N [S]=S",
    "_[THEE]_=DH-IY [THING]=TH-IH-NG [THINK]=TH-IH-NG-K [TODAY]=T-AX-D-EY [TOGETHER]=T-AX-G-EH-DH-ER \
     [TOMORROW]=T-AX-M-AO-R-OW [TOTAL]=T-OW-T-AX-L [TOUCH]=T-AH-CH [TITLE]=T-AY-T-AX-L [THREAD]=TH-R-EH-D \
     [TRAVEL]=T-R-AE-V-AX-L [TCH]=CH [TEXAS]=T-EH-K-S-AX-S [TOWN]=T-AW-N [THIRD]=TH-ER-D _[THE]_=DH-AX \
     [TO]_=T-UW [THAT]_=DH-AE-T _[THIS]_=DH-IH-S _[THEY]=DH-EY _[THERE]=DH-EH-R [THER]=DH-ER [THEIR]=DH-EH-R \
     _[THAN]_=DH-AE-N _[THEM]_=DH-EH-M [THESE]_=DH-IY-Z _[THEN]=DH-EH-N [THROUGH]=TH-R-UW [THOSE]=DH-OW-Z \
     [THOUGH]_=DH-OW _[THUS]=DH-AH-S [TH]=TH #:[TED]_=T-IH-D S[TI]#N=CH [TI]O=SH [TI]A=SH [TIEN]=SH-AX-N \
     [TUR]#=CH-ER [TU]A=CH-UW _[TWO]=T-UW [T]=T",
    "_[UN]I=Y-UW-N _[UN]=AH-N _[UPON]=AX-P-AO-N @[UR]#=UH-R [UR]#=Y-UH-R [UR]=ER [U]^_=AH [U]^^=AH [UY]=AY \
     _G[U]#= G[U]%= G[U]#=W #N[U]=Y-UW @[U]=UW [U]=Y-UW",
    "[VALUE]=V-AE-L-Y-UW [VERSION]=V-ER-ZH-AX-N [VISIT]=V-IH-Z-IH-T [VOICE]=V-OY-S [VIEW]=V-Y-UW [V]=V",
    "[WANT]=W-AA-N-T _[WAS]_=W-AH-Z [WATER]=W-AO-T-ER [WHAT]_=W-AH-T [WINDOW]=W-IH-N-D-OW [WOMAN]=W-UH-M-AX-N \
     [WOMEN]=W-IH-M-EH-N [WEEK]=W-IY-K [WARE]=W-EH-R [WORLD]=W-ER-L-D _[WERE]=W-ER [WA]S=W-AA [WA]T=W-AA \
     [WHERE]=WH-EH-R [WHAT]=WH-AA-T [WHOL]=HH-OW-L [WHO]=HH-UW [WH]=WH [WAR]=W-AO-R [WOR]^=W-ER [WR]=R [W]=W",
    "[X]=K-S",
    "[YEAR]=Y-IH-R _[YOU'RE]=Y-AO-R [YOUR]=Y-AO-R [YOUNG]=Y-AH-NG _[YOU]=Y-UW _[YES]=Y-EH-S _[Y]=Y #:^[Y]_=IY \
     #:^[Y]I=IY _:[Y]_=AY _:[Y]#=AY _:[Y]^+:#=IH _:[Y]^#=AY [Y]=IH",
    "[ZERO]=Z-IH-R-OW [Z]=Z",
];
