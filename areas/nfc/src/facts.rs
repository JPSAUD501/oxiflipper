// SPDX-License-Identifier: GPL-3.0-only

//! What a fact of a card is, and how it is written: for a person as their language and their settings want it, and for a
//! program in one way only.

use core::fmt::{self, Write as _};

use oxiflipper_design::Text;
use oxiflipper_known_cards::{Date, Moment, Money, Number, Time};
use oxiflipper_ui::{
    Both, Language, Stays,
    settings::{Clock, DateOrder, Hours, Midnight, Settings},
};

/// How this person reads a number, a day and an hour.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Style {
    pub language: Language,
    date: DateOrder,
    hours: Hours,
    midnight: Midnight,
}

impl Style {
    pub fn of(settings: &Settings) -> Self {
        let Clock { hours, midnight, date } = settings.clock;
        Self { language: settings.language, date, hours, midnight }
    }

    /// With the clock as it is when nobody changed it.
    pub fn plain(language: Language) -> Self {
        let Clock { hours, midnight, date } = Clock::default();
        Self { language, date, hours, midnight }
    }
}

macro_rules! words {
    ($(#[$about:meta])* $name:ident { $($kind:ident = $key:literal $english:literal $portuguese:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
        pub enum $name {
            $($kind,)*
        }

        impl $name {
            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$kind),*];

            /// For a program. It stays the same when the words change.
            pub const fn key(self) -> &'static str {
                match self {
                    $(Self::$kind => $key,)*
                }
            }

            pub const fn words(self) -> Both {
                match self {
                    $(Self::$kind => Both($english, $portuguese),)*
                }
            }
        }
    };
}

words! {
    /// What a fact is about.
    What {
        AccessCode = "access_code" "Access code" "Acesso",
        Action = "action" "Action" "Ação",
        Amount = "amount" "Amount" "Valor",
        App = "app" "App" "App",
        At = "at" "When" "Quando",
        Authenticator = "authenticator" "Seal" "Lacre",
        Authority = "authority" "Authority" "Autoridade",
        Balance = "balance" "Balance" "Saldo",
        BalanceOfNew = "balance_if_since_october_2017" "Since 10/17" "Desde 10/17",
        BalanceOfOld = "balance_if_before_october_2017" "Before 10/17" "Até 9/17",
        Birthday = "birthday" "Birthday" "Nascimento",
        Blank = "is_blank" "Never sold" "Não vendido",
        Blocked = "is_blocked" "Blocked" "Bloqueado",
        Bluetooth = "bluetooth" "Bluetooth" "Bluetooth",
        Buyer = "holder_kind" "Holder" "Titular",
        CanChange = "has_changes" "Changes" "Baldeação",
        Change = "is_change" "Change" "Baldeação",
        City = "city" "City" "Cidade",
        Color = "color" "Color" "Cor",
        Contact = "contact" "Contact" "Contato",
        Count = "count" "Count" "Contagem",
        Country = "country" "Country" "País",
        Currency = "currency" "Currency" "Moeda",
        Damaged = "is_damaged" "Damaged" "Com defeito",
        Direction = "direction" "Direction" "Sentido",
        Door = "door" "Door" "Porta",
        Expires = "expires" "Expires" "Validade",
        Fare = "fare" "Fare" "Tarifa",
        Gate = "gate" "Gate" "Catraca",
        History = "history" "History" "Histórico",
        Holder = "holder" "Name" "Nome",
        InPhone = "is_in_phone" "In a phone" "No celular",
        Issued = "issued" "Issued" "Emitido",
        Issuer = "issuer" "Issuer" "Emissor",
        LastOnline = "last_online" "Last online" "Último online",
        LastUse = "last_use" "Last use" "Último uso",
        Latest = "latest" "At the latest" "Prazo final",
        Layout = "layout" "Layout" "Formato",
        Line = "line" "Line" "Linha",
        Link = "link" "Link" "Link",
        Linked = "is_of_organization" "Of a company" "De empresa",
        Locked = "is_locked" "Locked" "Travado",
        LooksWrong = "is_wrong" "Looks wrong" "Não confere",
        Machine = "machine" "Machine" "Máquina",
        MachineKind = "machine_kind" "Read by" "Lido por",
        Made = "made" "Made" "Fabricado",
        Mail = "mail" "Mail" "E-mail",
        Message = "message" "Message" "Mensagem",
        Mission = "mission" "Trip" "Viagem",
        MissingList = "missing_list" "Missing on SD" "Falta no SD",
        Network = "network" "Network" "Rede",
        Number = "number" "Number" "Número",
        Off = "off" "Got off" "Desceu",
        OffAt = "off_at" "Off at" "Desceu às",
        On = "on" "Got on" "Embarcou",
        Operator = "operator" "Run by" "Operador",
        OrElse = "or_else" "Or it is" "Ou então é",
        Other = "other" "Other" "Outro",
        Passengers = "passengers" "People" "Pessoas",
        PaidWith = "paid_with" "Paid with" "Pago com",
        Payments = "payments" "Payments" "Pagamentos",
        Phone = "phone" "Phone" "Telefone",
        PinTries = "pin_tries" "PIN tries" "PIN, restam",
        Place = "place" "Place" "Lugar",
        Price = "price" "Price" "Preço",
        Process = "process" "What for" "Para quê",
        Product = "product" "Product" "Produto",
        Provider = "provider" "Provider" "Empresa",
        Rest = "rest" "The rest" "O resto",
        Restriction = "restriction" "Restriction" "Restrição",
        Result = "result" "Result" "Resultado",
        Sale = "sale" "Sale" "Venda",
        Sector = "sector" "Area" "Região",
        Seller = "seller" "Sold by" "Vendido por",
        Sequence = "sequence" "Sequence" "Sequência",
        Serial = "serial" "Serial" "Série",
        Shop = "shop" "Shop" "Loja",
        Signature = "signature" "Signature" "Assinatura",
        Sold = "sold" "Sold on" "Vendido em",
        State = "state" "State" "Situação",
        Station = "station" "Station" "Estação",
        Stop = "stop" "Stop" "Parada",
        Terminal = "terminal" "Terminal" "Terminal",
        Test = "is_test" "Only a test" "Só um teste",
        Text = "text" "Text" "Texto",
        ThisWeek = "trips_this_week" "This week" "Na semana",
        Ticket = "ticket" "Ticket" "Bilhete",
        TimeUsed = "time_used" "Time used" "Tempo usado",
        TopsUpItself = "tops_up_itself" "Auto top-up" "Autorrecarga",
        Transport = "transport" "Transport" "Transporte",
        TripBegan = "trip_began" "Trip began" "Viagem desde",
        TripsBought = "trips_bought" "Trips bought" "Compradas",
        TripsLeft = "trips_left" "Trips left" "Restantes",
        TripTime = "trip_time" "Trip up to" "Dura até",
        Type = "type" "Type" "Tipo",
        Updated = "updated" "Last update" "Atualizado",
        Used = "is_used" "Used" "Usado",
        ValidFrom = "valid_from" "Valid from" "Vale desde",
        ValidUntil = "valid_until" "Valid until" "Vale até",
        Vehicle = "vehicle" "Vehicle" "Veículo",
        Version = "version" "Version" "Versão",
        Wifi = "wifi" "Wi-Fi" "Wi-Fi",
        Zones = "zones" "Zones" "Zonas",
    }
}

words! {
    /// A value that is one of a few.
    Word {
        Active = "active" "In use" "Em uso",
        Anonymous = "anonymous" "Nobody named" "Sem nome",
        AutomaticTopUp = "automatic_top_up" "Automatic top-up" "Recarga automática",
        BankMachine = "bank_machine" "Bank machine" "Caixa eletrônico",
        Blocked = "blocked" "Blocked" "Bloqueado",
        Bonus = "bonus" "Bonus" "Bônus",
        Bus = "bus" "Bus" "Ônibus",
        BusTicket = "bus_ticket" "Bus ticket" "Bilhete de ônibus",
        Canceled = "canceled" "Canceled" "Cancelado",
        CannotInvalidate = "cannot_invalidate" "Not taken off" "Não foi baixado",
        Card = "card" "Card" "Cartão",
        Cash = "cash" "Cash" "Dinheiro",
        ChangeIn = "entry_at_change" "In, at a change" "Entrada, baldeação",
        ChangeOut = "exit_at_change" "Out, at a change" "Saída, baldeação",
        Check = "check" "Check" "Cheque",
        Checkout = "checkout" "Checkout" "Caixa",
        Coach = "coach" "Coach" "Ônibus de viagem",
        DistanceFare = "off_distance_fare" "Off, by distance" "Saída, por distância",
        DoesNotMatch = "does_not_match" "Does not match" "Não confere",
        Empty = "empty" "Empty" "Vazio",
        Entry = "entry" "In" "Entrada",
        Erasable = "erasable" "Can be erased" "Pode ser apagado",
        Exit = "exit" "Out" "Saída",
        Expired = "expired" "Expired" "Vencido",
        FareAdjustment = "fare_adjustment" "Fare adjustment" "Ajuste de tarifa",
        Ferry = "ferry" "Ferry" "Balsa",
        FerryOrTram = "ferry_or_tram" "Ferry or tram" "Balsa ou bonde",
        FlatFare = "off_flat_fare" "Off, one price" "Saída, preço único",
        Fraud = "disabled_for_fraud" "Blocked for fraud" "Bloqueado por fraude",
        FromOther = "transfer_from_other" "On, from another" "Entrada, veio de outro",
        FromSame = "transfer_from_same" "On, from the same" "Entrada, veio do mesmo",
        FromStreet = "entry_from_street" "In, from the street" "Entrada, da rua",
        Gate = "gate" "Gate" "Catraca",
        Good = "good" "Good" "Certo",
        Identified = "identified" "Identified" "Identificado",
        Inspection = "inspection" "Inspection" "Fiscalização",
        Invalid = "invalid" "Not valid" "Inválido",
        Invalidation = "invalidation" "Invalidation" "Invalidação",
        Issued = "issued" "Card sold" "Cartão vendido",
        Maybe = "maybe" "Maybe" "Talvez",
        Metro = "metro" "Metro" "Metrô",
        Month = "month" "Month" "Mês",
        NeedsKey = "needs_key" "Needs a key" "Pede chave",
        New = "new" "New" "Novo",
        NewJourney = "new_journey" "On" "Entrada",
        No = "no" "No" "Não",
        NoRoom = "no_room" "No room for it" "Não coube",
        NoStart = "off_without_start" "Off, without on" "Saída sem entrada",
        NotRead = "not_read" "Not read" "Não foi lido",
        NotValidable = "not_validable" "Cannot be used" "Não pode ser usado",
        OfNetwork = "of_network" "Of the network" "Da rede",
        OfNxp = "nxp" "Right, of NXP" "Certa, da NXP",
        Office = "office" "Ticket office" "Bilheteria",
        OffByItself = "off_automatic" "Off, by itself" "Saída automática",
        OnBoard = "on_board" "On board" "A bordo",
        OneDay = "one_day" "1 day" "1 dia",
        Parking = "parking" "Parking" "Estacionamento",
        Personalized = "personalized" "Personal" "Pessoal",
        Phone = "phone" "Phone" "Celular",
        Purchase = "purchase" "Purchase" "Compra",
        Refunded = "refunded" "Refunded" "Reembolsado",
        Rejected = "rejected" "Refused" "Recusado",
        Remote = "remote" "From afar" "À distância",
        Reversal = "reversal" "Taken back" "Estornado",
        Sale = "sale" "Sale" "Venda",
        SecondEntry = "second_entry" "Second time in" "Segunda entrada",
        SecondExit = "second_exit" "Second time out" "Segunda saída",
        SelfDrive = "self_drive" "Rented vehicle" "Veículo alugado",
        Single = "single" "1 trip" "1 viagem",
        StudentMonth = "student_month" "Month, student" "Mês, estudante",
        Street = "street" "On the street" "Na rua",
        Suspended = "suspended" "Suspended" "Suspenso",
        Taxi = "taxi" "Taxi" "Táxi",
        Test = "test" "Test" "Teste",
        ThreeDays = "three_days" "3 days" "3 dias",
        Ticket = "ticket" "Ticket" "Bilhete",
        TicketMachine = "ticket_machine" "Ticket machine" "Máquina de bilhete",
        ToBeRenewed = "to_be_renewed" "To be renewed" "Para renovar",
        Toll = "toll" "Toll" "Pedágio",
        TopUp = "top_up" "Top-up" "Recarga",
        ToStreet = "exit_to_street" "Out, to the street" "Saída, para a rua",
        Train = "train" "Train" "Trem",
        Tram = "tram" "Tram" "Bonde",
        TransferOrFault = "transfer_or_fault" "Change or fault" "Baldeação ou falha",
        Trip = "trip" "Trip" "Viagem",
        Trips = "trips" "Trips" "Viagens",
        Unknown = "unknown" "Unknown" "Desconhecido",
        Used = "used" "Used" "Usado",
        Validation = "validation" "Validation" "Validação",
        VendingMachine = "vending_machine" "Vending machine" "Máquina de venda",
        Voucher = "voucher" "Voucher" "Vale",
        Week = "week" "Week" "Semana",
        White = "white" "White" "Branca",
        WrongZone = "wrong_zone" "Wrong zone" "Zona errada",
        Yes = "yes" "Yes" "Sim",
    }
}

/// What a card says of it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Value {
    Money(Money),
    /// In the smallest unit of a currency that is a fact of its own, with so many digits after the point.
    Amount {
        amount: u64,
        decimals: u8,
    },
    Count(u32),
    Number(Number),
    Day(Date),
    /// A year and one of its months.
    Month(u16, u8),
    Moment(Moment),
    Time(Time),
    /// A stretch of time.
    Seconds(u32),
    /// Of the fares around a city.
    Zone(u8),
    Word(Word),
    /// From the card or from a list of names.
    Text(Text<48>),
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Fact {
    pub what: What,
    pub value: Value,
}

macro_rules! into_value {
    ($($from:ty: $value:ident => $as:expr,)*) => {
        $(impl From<$from> for Value {
            fn from($value: $from) -> Self {
                $as
            }
        })*
    };
}

into_value! {
    Money: money => Self::Money(money),
    Number: number => Self::Number(number),
    Date: day => Self::Day(day),
    Moment: at => Self::Moment(at),
    Time: time => Self::Time(time),
    Word: word => Self::Word(word),
    bool: is_so => Self::Word(if is_so { Word::Yes } else { Word::No }),
    u8: count => Self::Count(count.into()),
    u16: count => Self::Count(count.into()),
    u32: count => Self::Count(count),
    &str: text => Self::Text(Text::of(text)),
    fmt::Arguments<'_>: text => Self::Text(Text::from_format(text)),
}

impl Value {
    /// When it happened, for the end of a row.
    pub(crate) fn day(&self) -> Option<Date> {
        match self {
            Self::Day(day) => Some(*day),
            Self::Moment(at) => Some(at.date),
            _ => None,
        }
    }

    pub fn say(&self, style: Style) -> impl fmt::Display + '_ {
        Said(self, style)
    }

    /// As a program reads it: `12.50 USD`, `2026-12-25T14:30`, `yes`.
    pub fn plain(&self) -> impl fmt::Display + '_ {
        Plain(self)
    }
}

/// The whole units and the rest, for a point between them.
fn split(amount: u64, decimals: u8) -> (u64, Option<(u64, usize)>) {
    let one = 10_u64.pow(decimals.into());
    (amount / one, (decimals > 0).then_some((amount % one, decimals.into())))
}

/// An amount with a mark between thousands.
fn write_amount(out: &mut fmt::Formatter<'_>, amount: u64, decimals: u8, language: Language) -> fmt::Result {
    let (point, mark) = match language {
        Language::English => ('.', ','),
        Language::Portuguese => (',', '.'),
    };
    let (whole, rest) = split(amount, decimals);
    let digits = Text::<20>::from_format(format_args!("{whole}"));
    let count = digits.as_str().len();
    for (at, digit) in digits.as_str().chars().enumerate() {
        if at > 0 && (count - at).is_multiple_of(3) {
            out.write_char(mark)?;
        }
        out.write_char(digit)?;
    }
    rest.map_or(Ok(()), |(rest, digits)| write!(out, "{point}{rest:0digits$}"))
}

const fn sign(amount: i32) -> &'static str {
    if amount < 0 { "-" } else { "" }
}

struct Said<'a>(&'a Value, Style);

impl fmt::Display for Said<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(value, style) = *self;
        let day = |out: &mut fmt::Formatter<'_>, Date { year, month, day }: Date| match style.date {
            DateOrder::DayFirst => write!(out, "{day:02}/{month:02}/{year}"),
            DateOrder::MonthFirst => write!(out, "{month:02}/{day:02}/{year}"),
            DateOrder::YearFirst => write!(out, "{year}/{month:02}/{day:02}"),
        };
        let time = |out: &mut fmt::Formatter<'_>, Time { hour, minute, .. }: Time| match (style.hours, style.midnight) {
            (Hours::H24, _) => write!(out, "{hour:02}:{minute:02}"),
            (Hours::H12, midnight) => {
                let of_12 = match (hour % 12, hour, midnight) {
                    (0, 0, Midnight::Zero) => 0,
                    (0, ..) => 12,
                    (hour, ..) => hour,
                };
                write!(out, "{of_12:02}:{minute:02} {}", if hour < 12 { "AM" } else { "PM" })
            }
        };
        match value {
            Value::Money(Money { amount, currency }) => {
                write!(out, "{} {}", currency.code(), sign(*amount))?;
                write_amount(out, amount.unsigned_abs().into(), currency.decimals(), style.language)
            }
            Value::Amount { amount, decimals } => write_amount(out, *amount, *decimals, style.language),
            Value::Count(count) => write!(out, "{count}"),
            Value::Number(number) => write!(out, "{number}"),
            Value::Day(date) => day(out, *date),
            Value::Month(year, month) => match style.date {
                DateOrder::YearFirst => write!(out, "{year}/{month:02}"),
                DateOrder::DayFirst | DateOrder::MonthFirst => write!(out, "{month:02}/{year}"),
            },
            Value::Moment(at) => {
                day(out, at.date)?;
                out.write_char(' ')?;
                time(out, at.time)
            }
            Value::Time(at) => time(out, *at),
            Value::Seconds(seconds) => {
                let parts = [(seconds / 3600, "h"), (seconds / 60 % 60, "min"), (seconds % 60, "s")];
                let mut is_first = true;
                for (count, unit) in parts.into_iter().filter(|(count, _)| *count > 0) {
                    write!(out, "{}{count} {unit}", if is_first { "" } else { " " })?;
                    is_first = false;
                }
                if is_first { out.write_str("0 s") } else { Ok(()) }
            }
            Value::Zone(zone) => match style.language {
                Language::English => write!(out, "Zone {zone}"),
                Language::Portuguese => write!(out, "Zona {zone}"),
            },
            Value::Word(word) => out.write_str(word.words().of(style.language)),
            Value::Text(text) => out.write_str(text.as_str()),
        }
    }
}

struct Plain<'a>(&'a Value);

impl fmt::Display for Plain<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let amount = |out: &mut fmt::Formatter<'_>, amount, decimals| {
            let (whole, rest) = split(amount, decimals);
            write!(out, "{whole}")?;
            rest.map_or(Ok(()), |(rest, digits)| write!(out, ".{rest:0digits$}"))
        };
        match self.0 {
            Value::Money(money) => {
                out.write_str(sign(money.amount))?;
                amount(out, money.amount.unsigned_abs().into(), money.currency.decimals())?;
                write!(out, " {}", money.currency.code())
            }
            Value::Amount { amount: all, decimals } => amount(out, *all, *decimals),
            Value::Count(count) => write!(out, "{count}"),
            Value::Number(number) => write!(out, "{}", number.plain()),
            Value::Day(Date { year, month, day }) => write!(out, "{year}-{month:02}-{day:02}"),
            Value::Month(year, month) => write!(out, "{year}-{month:02}"),
            Value::Moment(Moment { date: Date { year, month, day }, time: Time { hour, minute, .. } }) => {
                write!(out, "{year}-{month:02}-{day:02}T{hour:02}:{minute:02}")
            }
            Value::Time(Time { hour, minute, .. }) => write!(out, "{hour:02}:{minute:02}"),
            Value::Seconds(seconds) => write!(out, "{seconds} s"),
            Value::Zone(zone) => write!(out, "zone {zone}"),
            Value::Word(word) => out.write_str(word.key()),
            // A line is one fact, whatever a card has in its text.
            Value::Text(text) => {
                text.as_str().chars().try_for_each(|letter| out.write_char(if letter == '\n' { ' ' } else { letter }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::vec::Vec;

    use oxiflipper_design as design;
    use oxiflipper_design::{Canvas, Content, Details, Fit, Frame, Scroll, Turn, View};

    use super::*;

    /// The pictures have only a few of them.
    #[test]
    fn every_name_and_every_word_can_be_read() {
        let mut broken = Vec::new();
        for turn in Turn::ALL {
            for language in Language::ALL {
                let mut look = |name, value| {
                    let facts = [design::Fact::new(name, value)];
                    let scroll = Scroll::default();
                    let mut frame = Frame::new();
                    let content = Content::Details(Details { facts: &facts, scroll: &scroll });
                    View::new("NFC", content).draw(&mut Canvas::new(&mut frame, turn, design::Moment::default()));
                    if frame.fit() > Fit::Whole {
                        broken.push((turn, name, value));
                    }
                };
                What::ALL.iter().for_each(|what| look(what.words().of(language), "1"));
                Word::ALL.iter().for_each(|word| look("1", word.words().of(language)));
            }
        }
        assert!(broken.is_empty(), "{broken:#?}");
    }
}
