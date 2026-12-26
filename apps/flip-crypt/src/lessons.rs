// SPDX-License-Identifier: GPL-3.0-only

//! What each method is, how it works by an example that the app gives too, and whether it keeps a secret today.

use oxiflipper_kit::{Both, Language};

use crate::method::Method;

impl Method {
    pub fn lesson(self, language: Language) -> &'static str {
        let lesson = match self {
            Self::Aes128 => Both {
                english: "The cipher behind Wi-Fi, web pages and full disks since 2001. It takes blocks of 16 bytes and \
                    mixes each one ten times with keys made from yours.\n\
                    Here it runs in counter mode: it encrypts the numbers 0, 1, 2 and so on, and what comes out hides \
                    your text, byte by byte. The secret is written in hex.\n\
                    AES is still safe. This use of it is only to learn: the count always starts at 0, so two texts \
                    with the same key give each other away.",
                portuguese: "A cifra por trás do Wi-Fi, das páginas da web e dos discos desde 2001. Ela pega blocos de \
                    16 bytes e mistura cada um dez vezes com chaves feitas da sua.\n\
                    Aqui ela roda em modo contador: cifra os números 0, 1, 2 e assim por diante, e o que sai esconde o \
                    seu texto, byte por byte. O segredo é escrito em hex.\n\
                    O AES ainda é seguro. Este uso dele é só para aprender: a conta sempre começa em 0, então dois \
                    textos com a mesma chave entregam um ao outro.",
            },
            Self::Affine => Both {
                english: "Each letter is a number, from A = 0 to Z = 25. The secret is a times the number, plus b, and \
                    what is over 26 goes round.\n\
                    With a = 5 and b = 8, HELLO is RCLLA.\n\
                    a has to be odd and not 13, or two letters would become the same. That leaves 312 keys, so a \
                    computer tries them all at once.\n\
                    The FlipCrypt of Momentum counts from A = 1. For one of its texts, b here is its a plus its b, \
                    minus 1. When that is over 30, take 26 away.",
                portuguese: "Cada letra é um número, de A = 0 a Z = 25. O segredo é a vezes o número, mais b, e o que \
                    passa de 26 dá a volta.\n\
                    Com a = 5 e b = 8, HELLO vira RCLLA.\n\
                    O a tem que ser ímpar e diferente de 13, senão duas letras virariam a mesma. Sobram 312 chaves, e \
                    um computador testa todas num instante.\n\
                    O FlipCrypt do Momentum conta a partir de A = 1. Para um texto dele, o b daqui é o a mais o b de \
                    lá, menos 1. Se passar de 30, tire 26.",
            },
            Self::Atbash => Both {
                english: "The alphabet turned round: A becomes Z, B becomes Y, and so on. It comes from Hebrew, and \
                    its name is the first letter, the last, the second and the one before the last.\n\
                    HELLO is SVOOL. Doing it again brings the text back.\n\
                    There is no key, so whoever knows the trick reads it.",
                portuguese: "O alfabeto ao contrário: A vira Z, B vira Y, e assim por diante. Vem do hebraico, e o nome \
                    são a primeira letra, a última, a segunda e a penúltima.\n\
                    HELLO vira SVOOL. Fazer de novo traz o texto de volta.\n\
                    Não há chave, então quem conhece o truque lê.",
            },
            Self::Baconian => Both {
                english: "Francis Bacon wrote each letter with five of only two kinds, in 1605: A is AAAAA, B is AAAAB, \
                    C is AAABA. It is counting in binary, long before computers.\n\
                    HI is AABBBABAAA.\n\
                    The secret was where nobody looked for it: the two kinds were two shapes of letters, inside of a \
                    text about something else.\n\
                    This is the version with 26 letters. The first one had 24, with I and J as one, and U and V too.",
                portuguese: "Francis Bacon escreveu cada letra com cinco de só dois tipos, em 1605: A é AAAAA, B é \
                    AAAAB, C é AAABA. É contar em binário, muito antes dos computadores.\n\
                    HI vira AABBBABAAA.\n\
                    O segredo ficava onde ninguém procurava: os dois tipos eram dois formatos de letra, dentro de um \
                    texto sobre outra coisa.\n\
                    Esta é a versão com 26 letras. A primeira tinha 24, com I e J como uma só, e U e V também.",
            },
            Self::Beaufort => Both {
                english: "A cousin of Vigenere. Each letter of the text is taken away from a letter of the key, and the \
                    key goes on again and again.\n\
                    With the key KEY, HELLO is DANZQ.\n\
                    Doing it again with the same key brings the text back, so there is only one thing to learn. The \
                    machines of the Second World War by Hagelin worked in this way.\n\
                    A long text shows how long the key is, and then it falls.",
                portuguese: "Um primo de Vigenère. Cada letra do texto é tirada de uma letra da chave, e a chave se \
                    repete.\n\
                    Com a chave KEY, HELLO vira DANZQ.\n\
                    Fazer de novo com a mesma chave traz o texto de volta, então só há uma coisa a aprender. As \
                    máquinas de Hagelin, na Segunda Guerra, funcionavam assim.\n\
                    Um texto longo mostra o tamanho da chave, e então ele cai.",
            },
            Self::Caesar => Both {
                english: "Each letter goes the same number of places on in the alphabet, and after Z comes A. Julius \
                    Caesar wrote to his generals with 3.\n\
                    With 3, HELLO is KHOOR.\n\
                    There are only 25 shifts to try, because 26 brings each letter back to itself. The letter that is \
                    there most often gives it away too: it is often an E.",
                portuguese: "Cada letra anda o mesmo número de casas no alfabeto, e depois do Z vem o A. Júlio César \
                    escrevia aos generais com 3.\n\
                    Com 3, HELLO vira KHOOR.\n\
                    Só há 25 passos para testar, porque 26 traz cada letra de volta a ela mesma. A letra que mais \
                    aparece também entrega: em português, quase sempre é um A ou um E.",
            },
            Self::Playfair => Both {
                english: "It hides pairs of letters, not single ones. The key fills a square of 5 by 5, and the rest of \
                    the alphabet follows, with I and J as one.\n\
                    Two letters in one row become those to their right. Two in one column become those under them. Any \
                    others trade their columns. An X goes between two that are the same, and after a last one that is \
                    alone.\n\
                    With the key MONARCHY, HELLO is cfsupm.\n\
                    Wheatstone made it in 1854, and armies used it until the Second World War. Spaces and signs are \
                    left out.",
                portuguese: "Ela esconde pares de letras, e não uma por uma. A chave enche um quadrado de 5 por 5, e o \
                    resto do alfabeto vem depois, com I e J como uma só.\n\
                    Duas letras na mesma linha viram as da direita. Duas na mesma coluna viram as de baixo. As outras \
                    trocam de coluna. Um X entra entre duas iguais, e depois de uma última que ficou só.\n\
                    Com a chave MONARCHY, HELLO vira cfsupm.\n\
                    Wheatstone a criou em 1854, e exércitos a usaram até a Segunda Guerra. Espaços e sinais ficam de \
                    fora.",
            },
            Self::Polybius => Both {
                english: "The alphabet in a square of 5 by 5, with I and J in one place. A letter is its row and its \
                    column.\n\
                    HELLO is 2315313134.\n\
                    The Greek Polybius wrote about it more than 2000 years ago: with torches, one hill told the other \
                    two numbers. Prisoners have knocked it on walls since.\n\
                    It has no key, so it is a way to send, and not to hide. Spaces and signs are left out.",
                portuguese: "O alfabeto num quadrado de 5 por 5, com I e J no mesmo lugar. Uma letra é a sua linha e a \
                    sua coluna.\n\
                    HELLO vira 2315313134.\n\
                    O grego Políbio falou dele há mais de 2000 anos: com tochas, um morro dizia dois números ao outro. \
                    Desde então, presos o batem nas paredes.\n\
                    Não tem chave, então serve para enviar, e não para esconder. Espaços e sinais ficam de fora.",
            },
            Self::Porta => Both {
                english: "Giovanni Battista della Porta wrote of it in 1563. A letter from the first half of the \
                    alphabet always becomes one of the second half, and the other way round. The key says which, and \
                    two of its letters do the same: A and B, C and D.\n\
                    With the key KEY, HELLO is ZTXQM.\n\
                    Doing it again with the same key brings the text back.\n\
                    It is as weak as Vigenere, with only 13 alphabets and not 26.",
                portuguese: "Giovanni Battista della Porta falou dela em 1563. Uma letra da primeira metade do alfabeto \
                    sempre vira uma da segunda, e vice-versa. A chave diz qual, e duas letras dela fazem o mesmo: A e \
                    B, C e D.\n\
                    Com a chave KEY, HELLO vira ZTXQM.\n\
                    Fazer de novo com a mesma chave traz o texto de volta.\n\
                    É tão fraca quanto Vigenère, com só 13 alfabetos e não 26.",
            },
            Self::RailFence => Both {
                english: "The letters stay as they are, and only change places. The text goes down and up over some \
                    rows, like a fence, and then it is read row by row.\n\
                    With 3 rows, HELLO is HOELL.\n\
                    Spaces and signs change places too. The key is how many rows there are, so there is not much to \
                    try.",
                portuguese: "As letras continuam as mesmas, e só mudam de lugar. O texto desce e sobe por algumas \
                    linhas, como uma cerca, e depois é lido linha por linha.\n\
                    Com 3 linhas, HELLO vira HOELL.\n\
                    Espaços e sinais também mudam de lugar. A chave é quantas linhas há, então não há muito o que \
                    testar.",
            },
            Self::Rc4 => Both {
                english: "Ron Rivest made it in 1987. The key shuffles the numbers from 0 to 255, and then they give a \
                    stream of bytes that hides the text, one by one. The secret is written in hex.\n\
                    It is short and fast, so it was in the first Wi-Fi and in web pages. Its first bytes give the key \
                    away, little by little, and that is how the old WEP networks fell. Nobody should use it now.",
                portuguese: "Ron Rivest a criou em 1987. A chave embaralha os números de 0 a 255, e então eles dão uma \
                    sequência de bytes que esconde o texto, um por um. O segredo é escrito em hex.\n\
                    É curta e rápida, por isso estava no primeiro Wi-Fi e nas páginas da web. Os primeiros bytes \
                    entregam a chave aos poucos, e foi assim que as redes WEP caíram. Ninguém deveria usá-la hoje.",
            },
            Self::Rot13 => Both {
                english: "The cipher of Caesar with 13 places, half of the alphabet. So doing it again brings the text \
                    back.\n\
                    HELLO is URYYB.\n\
                    It hides nothing from who wants to know. On the first forums it was for the end of a film or the \
                    answer of a riddle, so that nobody read it by accident.",
                portuguese: "A cifra de César com 13 casas, metade do alfabeto. Por isso, fazer de novo traz o texto de \
                    volta.\n\
                    HELLO vira URYYB.\n\
                    Ela não esconde nada de quem quer saber. Nos primeiros fóruns servia para o fim de um filme ou a \
                    resposta de uma charada, para ninguém ler sem querer.",
            },
            Self::Scytale => Both {
                english: "The Spartans wound a strip of leather around a rod, and wrote along the rod. Off the rod, the \
                    letters are out of order. Around another one as thick, they can be read again.\n\
                    The key is how many letters go once around. With 3, HELLO is HLOEL.\n\
                    There are few rods to try, so it was never much of a secret.",
                portuguese: "Os espartanos enrolavam uma tira de couro num bastão e escreviam ao longo dele. Fora do \
                    bastão, as letras ficam fora de ordem. Em outro da mesma grossura, voltam a ser lidas.\n\
                    A chave é quantas letras cabem numa volta. Com 3, HELLO vira HLOEL.\n\
                    Há poucos bastões para testar, então nunca foi um grande segredo.",
            },
            Self::Vigenere => Both {
                english: "A Caesar for each letter: every letter of the key says how far one letter of the text goes, \
                    and the key goes on again and again.\n\
                    With the key KEY, HELLO is RIJVS.\n\
                    The same letter comes out in many ways, so counting letters does not help. For 300 years it was \
                    called the cipher that nobody can read. Then Babbage and Kasiski saw that what repeats in the \
                    secret tells how long the key is.",
                portuguese: "Um César para cada letra: cada letra da chave diz quanto anda uma letra do texto, e a chave \
                    se repete.\n\
                    Com a chave KEY, HELLO vira RIJVS.\n\
                    A mesma letra sai de muitos jeitos, então contar letras não ajuda. Por 300 anos foi chamada de \
                    cifra indecifrável. Até que Babbage e Kasiski viram que o que se repete no segredo diz o tamanho \
                    da chave.",
            },
            Self::Blake2s => Both {
                english: "A hash with 32 bytes, from 2012. It is as strong as SHA-256 and takes less work, also on \
                    small chips like the one in your Flipper.\n\
                    It comes from BLAKE, which came close to being SHA-3. Its larger brother BLAKE2b is for computers, \
                    and is in many programs that keep passwords and copies of files.\n\
                    It is safe today.",
                portuguese: "Um hash de 32 bytes, de 2012. É tão forte quanto o SHA-256 e dá menos trabalho, também em \
                    chips pequenos como o do seu Flipper.\n\
                    Vem do BLAKE, que quase foi o SHA-3. O irmão maior, BLAKE2b, é para computadores, e está em muitos \
                    programas que guardam senhas e cópias de arquivos.\n\
                    É seguro hoje.",
            },
            Self::Fnv1a => Both {
                english: "A hash with 32 bits that fits in two lines: for each byte, mix it in and multiply with \
                    16777619. Fowler, Noll and Vo gave it their names in 1991.\n\
                    Programs use it to find things fast in a table.\n\
                    It keeps nothing safe. Anyone can make another text with the same hash.",
                portuguese: "Um hash de 32 bits que cabe em duas linhas: para cada byte, misture-o e multiplique por \
                    16777619. Fowler, Noll e Vo deram o nome a ele em 1991.\n\
                    Programas o usam para achar coisas rápido numa tabela.\n\
                    Ele não protege nada. Qualquer um faz outro texto com o mesmo hash.",
            },
            Self::Md2 => Both {
                english: "The first hash of Ron Rivest that many used, from 1989, with 16 bytes. It was made for \
                    computers that worked with 8 bits at a time, and mixes with a table made from the digits of pi.\n\
                    It is slow, and there are ways to break it, so it is only history now.",
                portuguese: "O primeiro hash de Ron Rivest que muitos usaram, de 1989, com 16 bytes. Foi feito para \
                    computadores que trabalhavam com 8 bits por vez, e mistura com uma tabela feita dos dígitos de \
                    pi.\n\
                    É lento, e há jeitos de quebrá-lo, então hoje é só história.",
            },
            Self::Md5 => Both {
                english: "A hash with 16 bytes, by Ron Rivest in 1992. For years it was what a download was compared \
                    with.\n\
                    In 2004 two texts with the same MD5 were found, and now a phone makes them in seconds. It still \
                    shows that a file was damaged by accident. It does not show that nobody changed it.",
                portuguese: "Um hash de 16 bytes, de Ron Rivest, de 1992. Por anos foi com ele que se conferia um \
                    download.\n\
                    Em 2004 acharam dois textos com o mesmo MD5, e hoje um celular os faz em segundos. Ele ainda mostra \
                    que um arquivo se estragou por acidente. Não mostra que ninguém mexeu nele.",
            },
            Self::Murmur3 => Both {
                english: "A fast hash with 32 bits, by Austin Appleby. Its name is what it does over and over: multiply \
                    and rotate.\n\
                    Databases use it to spread things evenly over many places. It is shown as a number, as programs \
                    write it.\n\
                    It keeps nothing safe, because others can make texts that end in the same place.",
                portuguese: "Um hash rápido de 32 bits, de Austin Appleby. O nome é o que ele faz sem parar: multiplicar \
                    e rodar (multiply, rotate).\n\
                    Bancos de dados o usam para espalhar coisas por igual em muitos lugares. Aparece como um número, \
                    como os programas o escrevem.\n\
                    Ele não protege nada, porque outros podem fazer textos que caem no mesmo lugar.",
            },
            Self::Sha1 => Both {
                english: "A hash with 20 bytes, by the NSA in 1995. It signed web pages for years, and Git still names \
                    each change with it.\n\
                    In 2017 two files with the same SHA-1 were made. So what has to be safe uses SHA-256 now.",
                portuguese: "Um hash de 20 bytes, da NSA, de 1995. Assinou páginas da web por anos, e o Git ainda dá \
                    nome a cada mudança com ele.\n\
                    Em 2017 fizeram dois arquivos com o mesmo SHA-1. Por isso, o que tem que ser seguro usa SHA-256 \
                    hoje.",
            },
            Self::Sha224 => Both {
                english: "SHA-256 with another start and without its last 4 bytes, so 28 are left. It is for where each \
                    byte counts.\n\
                    What is cut away is never seen, so nobody can go on from a hash to that of a longer text as easily \
                    as with SHA-256.\n\
                    It is safe today.",
                portuguese: "O SHA-256 com outro começo e sem os últimos 4 bytes, então sobram 28. É para onde cada \
                    byte conta.\n\
                    O que foi cortado ninguém vê, então não é tão fácil continuar de um hash para o de um texto mais \
                    longo como no SHA-256.\n\
                    É seguro hoje.",
            },
            Self::Sha256 => Both {
                english: "The hash of today, with 32 bytes, from 2001. It is in web pages, in updates, in Bitcoin, and \
                    in security keys.\n\
                    Change one letter of the text and about half of the bits change. Try it.\n\
                    Nobody has found two texts with the same SHA-256.",
                portuguese: "O hash de hoje, com 32 bytes, de 2001. Está nas páginas da web, nas atualizações, no \
                    Bitcoin e em chaves de segurança.\n\
                    Mude uma letra do texto e cerca de metade dos bits muda. Experimente.\n\
                    Ninguém achou dois textos com o mesmo SHA-256.",
            },
            Self::Sha384 => Both {
                english: "SHA-512 with another start, cut to 48 bytes. Governments ask for it where a secret has to last \
                    for long, and many web pages sign with it.\n\
                    Computers that work with 64 bits at a time do it faster than SHA-256. Your Flipper works with 32, \
                    so here it is slower.\n\
                    It is safe today.",
                portuguese: "O SHA-512 com outro começo, cortado em 48 bytes. Governos o pedem onde um segredo tem que \
                    durar muito, e muitas páginas da web assinam com ele.\n\
                    Computadores que trabalham com 64 bits por vez o fazem mais rápido que o SHA-256. O seu Flipper \
                    trabalha com 32, então aqui é mais lento.\n\
                    É seguro hoje.",
            },
            Self::Sha512 => Both {
                english: "The longest of the family, with 64 bytes. It works like SHA-256, with words twice as long and \
                    80 rounds and not 64.\n\
                    Linux systems have long kept passwords with it, thousands of times one after the other, so that who \
                    guesses has to wait too.\n\
                    It is safe today.",
                portuguese: "O mais longo da família, com 64 bytes. Funciona como o SHA-256, com palavras do dobro do \
                    tamanho e 80 voltas em vez de 64.\n\
                    Sistemas Linux guardam senhas com ele há muito tempo, milhares de vezes seguidas, para que quem \
                    tenta adivinhar também tenha que esperar.\n\
                    É seguro hoje.",
            },
            Self::SipHash => Both {
                english: "A short hash with a key, by Aumasson and Bernstein in 2012. Who does not have the 16 bytes of \
                    the key cannot say which hash a text has.\n\
                    It is there for a reason: people stopped web servers by sending names that all fell in the same \
                    place of a table. With a key, nobody knows which names those are. Python and Rust use a faster kind of \
                    it.\n\
                    This is SipHash-2-4, with 8 bytes, the lowest first.",
                portuguese: "Um hash curto com chave, de Aumasson e Bernstein, de 2012. Quem não tem os 16 bytes da \
                    chave não sabe dizer que hash um texto tem.\n\
                    Ele existe por um motivo: derrubavam servidores da web mandando nomes que caíam todos no mesmo \
                    lugar de uma tabela. Com uma chave, ninguém sabe quais são esses nomes. Python e Rust usam um tipo \
                    mais rápido dele.\n\
                    Este é o SipHash-2-4, com 8 bytes, o mais baixo primeiro.",
            },
            Self::XxHash64 => Both {
                english: "A hash with 64 bits made for speed, by Yann Collet. A computer goes through gigabytes with it \
                    in a second.\n\
                    It is in programs that pack files and in file systems, to see whether something was damaged.\n\
                    It keeps nothing safe from who wants to change a file.",
                portuguese: "Um hash de 64 bits feito para ser rápido, de Yann Collet. Um computador passa por \
                    gigabytes com ele num segundo.\n\
                    Está em programas que compactam arquivos e em sistemas de arquivos, para ver se algo se \
                    estragou.\n\
                    Ele não protege de quem quer mudar um arquivo.",
            },
            Self::Base32 => Both {
                english: "Any bytes, written with 32 signs: A to Z and 2 to 7. Each sign is 5 bits, so 5 bytes are 8 \
                    signs. The = at the end only fills up.\n\
                    Hello is JBSWY3DP.\n\
                    There are no small letters and no 0 or 1, so it can be read aloud. The codes that apps for logging \
                    in ask you to type are in Base32.\n\
                    It hides nothing: anyone can turn it back.",
                portuguese: "Quaisquer bytes, escritos com 32 sinais: A a Z e 2 a 7. Cada sinal são 5 bits, então 5 \
                    bytes são 8 sinais. O = no fim só completa.\n\
                    Hello vira JBSWY3DP.\n\
                    Não há minúsculas nem 0 ou 1, então dá para ditar. Os códigos que aplicativos de login pedem para \
                    digitar são em Base32.\n\
                    Não esconde nada: qualquer um desfaz.",
            },
            Self::Base58 => Both {
                english: "Any bytes as one long number, written with 58 signs. Those that look alike are left out: 0 \
                    and O, I and l.\n\
                    Hello is 9Ajdvzr.\n\
                    It comes from Bitcoin, where a wrong letter in an address could cost money.\n\
                    It hides nothing: anyone can turn it back.",
                portuguese: "Quaisquer bytes como um número longo, escrito com 58 sinais. Os que se parecem ficam de \
                    fora: 0 e O, I e l.\n\
                    Hello vira 9Ajdvzr.\n\
                    Vem do Bitcoin, onde uma letra errada num endereço podia custar dinheiro.\n\
                    Não esconde nada: qualquer um desfaz.",
            },
            Self::Base64 => Both {
                english: "Any bytes, written with 64 signs: A to Z, a to z, 0 to 9, + and /. Three bytes are four \
                    signs. The = at the end only fills up.\n\
                    Hello is SGVsbG8=.\n\
                    It is how pictures travel in e-mail and in web pages, where only text gets through. In addresses, \
                    - and _ take the place of + and /, and that is read here too.\n\
                    It hides nothing: anyone can turn it back.",
                portuguese: "Quaisquer bytes, escritos com 64 sinais: A a Z, a a z, 0 a 9, + e /. Três bytes são quatro \
                    sinais. O = no fim só completa.\n\
                    Hello vira SGVsbG8=.\n\
                    É assim que fotos viajam no e-mail e em páginas da web, onde só passa texto. Em endereços, - e _ \
                    ficam no lugar de + e /, e isso também é lido aqui.\n\
                    Não esconde nada: qualquer um desfaz.",
            },
        };
        lesson.of(language)
    }
}
