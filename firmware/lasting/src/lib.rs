// SPDX-License-Identifier: GPL-3.0-only

//! The tasks that go on until the device is off. Embassy has what starts a task, and what gives it its turn, in the flash
//! again for each of them, because it knows the type of its future. Here both only know where the future is and how it goes
//! on, so each of the many tasks adds little more than what it does.
//!
//! Embassy's macro makes them, which writes the name of this crate where it would write that of its own:
//!
//! ```ignore
//! #[embassy_executor::task(name = "light", embassy_executor = oxiflipper_firmware_lasting)]
//! ```

#![no_std]

pub use embassy_executor::{SpawnError, SpawnToken};

/// What the macro asks for under these names.
pub mod raw {
    use core::{
        cell::UnsafeCell,
        mem::{self, MaybeUninit},
        pin::Pin,
        ptr::NonNull,
        task::{Context, Poll, ready},
    };

    use embassy_executor::{
        SpawnError, SpawnToken,
        raw::{AvailableTask, TaskStorage},
    };

    /// As many tasks of one kind as can run at once, with their memory.
    pub struct TaskPool<F, const N: usize>([Task<F>; N]);

    struct Task<F> {
        runs: TaskStorage<Runs>,
        /// Of whoever claimed the task, until its future ended.
        place: UnsafeCell<MaybeUninit<F>>,
    }

    /// The future of a task, for an executor that does not know its type.
    struct Runs {
        future: NonNull<()>,
        go_on: unsafe fn(NonNull<()>, &mut Context<'_>) -> Poll<()>,
    }

    impl Future for Runs {
        type Output = ();

        fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
            // SAFETY: `TaskPool` put the two together, and the executor asks nobody again who was done.
            unsafe { (self.go_on)(self.future, context) }
        }
    }

    /// # Safety
    /// It is a future of this type in a place that it never leaves. Nobody else has it, and it did not end yet.
    unsafe fn go_on<F: Future>(future: NonNull<()>, context: &mut Context<'_>) -> Poll<()> {
        let mut future = future.cast::<F>();
        // SAFETY: as the caller promises.
        ready!(unsafe { Pin::new_unchecked(future.as_mut()) }.poll(context));
        // SAFETY: the same, and after this nobody looks at it any more.
        unsafe { future.drop_in_place() };
        Poll::Ready(())
    }

    impl<F: Future + 'static, const N: usize> TaskPool<F, N> {
        pub(crate) const fn new() -> Self {
            Self([const { Task { runs: TaskStorage::new(), place: UnsafeCell::new(MaybeUninit::uninit()) } }; N])
        }

        /// # Safety
        /// As Embassy wants it, which has the same name for what the macro calls: it is for an `async fn`.
        pub unsafe fn _spawn_async_fn<Make: FnOnce() -> F>(
            &'static self,
            name: Option<&'static str>,
            make: Make,
        ) -> Result<SpawnToken<Make>, SpawnError> {
            let free = self.0.iter().find_map(|task| Some((claim(&task.runs)?, NonNull::from(&task.place))));
            let (task, place) = free.ok_or(SpawnError::Busy)?;
            let future = place.cast::<F>();
            // SAFETY: the place has room for it, and is of whoever claimed the task.
            unsafe { put(future, make) };
            // SAFETY: as the caller promises.
            let token = unsafe { begin(task, Runs { future: future.cast(), go_on: go_on::<F> }, name) };
            // SAFETY: a token has the task and nothing else. Its type only says whether another executor can start it, and
            // that is so when what the future is made of can go there.
            Ok(unsafe { mem::transmute::<SpawnToken<Runs>, SpawnToken<Make>>(token) })
        }
    }

    fn claim(task: &'static TaskStorage<Runs>) -> Option<AvailableTask<Runs>> {
        AvailableTask::claim(task)
    }

    /// Apart, or the compiler would make it somewhere else first and then bring it here.
    ///
    /// # Safety
    /// Nothing is there, and it is of whoever asks.
    #[inline(never)]
    unsafe fn put<F>(place: NonNull<F>, make: impl FnOnce() -> F) {
        // SAFETY: as the caller promises.
        unsafe { place.write(make()) };
    }

    /// Once for all tasks. With the type of what its future is made of, each would have this for itself.
    ///
    /// # Safety
    /// As for [`TaskPool::_spawn_async_fn`].
    #[inline(never)]
    unsafe fn begin(task: AvailableTask<Runs>, runs: Runs, name: Option<&'static str>) -> SpawnToken<Runs> {
        // SAFETY: as the caller promises. `Runs` only has where that future is.
        let token = unsafe { task.__initialize_async_fn::<Runs>(|| runs) };
        if let Some(name) = name {
            token.metadata().set_name(name);
        }
        token
    }
}

/// As [`raw`].
#[doc(hidden)]
pub mod _export {
    pub use embassy_executor::_export::{TaskFn, TaskPoolHolder};

    use crate::raw::TaskPool;

    pub const fn task_pool_size<F: TaskFn<Args, Fut = Fut>, Args, Fut, const N: usize>(_: F) -> usize {
        size_of::<TaskPool<Fut, N>>()
    }

    pub const fn task_pool_align<F: TaskFn<Args, Fut = Fut>, Args, Fut, const N: usize>(_: F) -> usize {
        align_of::<TaskPool<Fut, N>>()
    }

    pub const fn task_pool_new<F: TaskFn<Args, Fut = Fut>, Args, Fut, const N: usize>(_: F) -> TaskPool<Fut, N>
    where
        Fut: Future + 'static,
    {
        TaskPool::new()
    }
}
